use std::env;
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use anyhow::{bail, Context, Result};

use crate::analyzer::{self, CommandOutput};
use crate::beacon::{BeaconDetector, BeaconEmitter};
use crate::cli::RunArgs;
use crate::event::{OutputEvent, Severity};
use crate::report::{
    new_run_id, Confidence, DiagnosticReport, Evidence, Filtered, ProblemScope, RootCause, Verdict,
};

pub fn run(args: RunArgs) -> Result<DiagnosticReport> {
    if args.command.is_empty() {
        bail!("missing command after --");
    }

    let cwd = args
        .cwd
        .canonicalize()
        .with_context(|| format!("could not resolve cwd {}", args.cwd.display()))?;
    let executable =
        resolve_executable(&args.command[0]).unwrap_or_else(|| PathBuf::from(&args.command[0]));
    let mut command = command_for(&executable, &args.command[1..]);
    command
        .current_dir(&cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let output = match command.output() {
        Ok(output) => output,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(command_start_failure(
                args.command,
                cwd.display().to_string(),
                error,
            ));
        }
        Err(error) => {
            return Ok(command_start_failure(
                args.command,
                cwd.display().to_string(),
                error,
            ));
        }
    };
    let command_output = CommandOutput {
        command: args.command,
        cwd: cwd.display().to_string(),
        cwd_path: cwd,
        exit_code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    };
    let analyzer = analyzer::select(args.analyzer.as_deref(), &command_output.command);

    Ok(analyzer.analyze(&command_output))
}

pub fn run_json_stream(args: RunArgs) -> Result<()> {
    if args.command.is_empty() {
        bail!("missing command after --");
    }

    let run_id = new_run_id();
    let cwd = args
        .cwd
        .canonicalize()
        .with_context(|| format!("could not resolve cwd {}", args.cwd.display()))?;
    let command_text = args.command.join(" ");
    let mut emitter = BeaconEmitter::new(run_id.clone());
    emit_event(OutputEvent::beacon(emitter.emit(
        "process.started",
        Severity::Info,
        format!("Started {command_text}"),
        serde_json::json!({
            "command": command_text,
            "cwd": cwd.display().to_string()
        }),
    )))?;

    let executable =
        resolve_executable(&args.command[0]).unwrap_or_else(|| PathBuf::from(&args.command[0]));
    let mut command = command_for(&executable, &args.command[1..]);
    command
        .current_dir(&cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let started_at = Instant::now();
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let mut report = command_start_failure(args.command, cwd.display().to_string(), error);
            set_report_run_id(&mut report, &run_id);
            emit_event(OutputEvent::beacon(emitter.emit(
                "process.exited",
                Severity::Error,
                "Command failed to start",
                serde_json::json!({
                    "exit_code": null,
                    "duration_ms": started_at.elapsed().as_millis()
                }),
            )))?;
            emit_event(OutputEvent::final_report(report))?;
            return Ok(());
        }
    };

    let stdout = child.stdout.take().expect("stdout was piped");
    let stderr = child.stderr.take().expect("stderr was piped");
    let (tx, rx) = mpsc::channel();
    spawn_reader("stdout", stdout, tx.clone());
    spawn_reader("stderr", stderr, tx);

    let mut stdout_text = String::new();
    let mut stderr_text = String::new();
    let mut detector = BeaconDetector::default();
    for (stream, line) in rx {
        if stream == "stdout" {
            stdout_text.push_str(&line);
        } else {
            stderr_text.push_str(&line);
        }

        for beacon in detector.observe_line(&line, &mut emitter) {
            emit_event(OutputEvent::beacon(beacon))?;
        }
    }

    let status = child.wait()?;
    let exit_code = status.code();
    let severity = if exit_code == Some(0) {
        Severity::Info
    } else {
        Severity::Error
    };
    emit_event(OutputEvent::beacon(emitter.emit(
        "process.exited",
        severity,
        match exit_code {
            Some(code) => format!("Command exited with code {code}"),
            None => "Command exited without an exit code".to_string(),
        },
        serde_json::json!({
            "exit_code": exit_code,
            "duration_ms": started_at.elapsed().as_millis()
        }),
    )))?;

    let command_output = CommandOutput {
        command: args.command,
        cwd: cwd.display().to_string(),
        cwd_path: cwd,
        exit_code,
        stdout: stdout_text,
        stderr: stderr_text,
    };
    let analyzer = analyzer::select(args.analyzer.as_deref(), &command_output.command);
    let mut report = analyzer.analyze(&command_output);
    set_report_run_id(&mut report, &run_id);
    emit_event(OutputEvent::final_report(report))?;

    Ok(())
}

pub fn emit_stdin_stream(output: &CommandOutput, mut report: DiagnosticReport) -> Result<()> {
    let run_id = report.run_id.clone();
    let mut emitter = BeaconEmitter::new(run_id.clone());
    let mut detector = BeaconDetector::default();

    emit_event(OutputEvent::beacon(emitter.emit(
        "process.started",
        Severity::Info,
        "Reading diagnostic stream from stdin",
        serde_json::json!({
            "command": output.command.join(" "),
            "cwd": output.cwd
        }),
    )))?;

    for line in output.stdout.lines() {
        for beacon in detector.observe_line(line, &mut emitter) {
            emit_event(OutputEvent::beacon(beacon))?;
        }
    }

    set_report_run_id(&mut report, &run_id);
    emit_event(OutputEvent::final_report(report))?;
    Ok(())
}

fn set_report_run_id(report: &mut DiagnosticReport, run_id: &str) {
    report.run_id = run_id.to_string();
    report.followups = vec![
        format!("lector query {} full_stack", run_id),
        format!("lector query {} raw", run_id),
    ];
}

fn spawn_reader(
    stream: &'static str,
    reader: impl io::Read + Send + 'static,
    tx: mpsc::Sender<(&'static str, String)>,
) {
    thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut buffer = Vec::new();
        while let Ok(bytes_read) = reader.read_until(b'\n', &mut buffer) {
            if bytes_read == 0 {
                break;
            }
            let line = String::from_utf8_lossy(&buffer).to_string();
            if tx.send((stream, line)).is_err() {
                break;
            }
            buffer.clear();
        }
    });
}

fn emit_event(event: OutputEvent) -> Result<()> {
    println!("{}", serde_json::to_string(&event)?);
    Ok(())
}

fn command_for(executable: &Path, args: &[String]) -> Command {
    if is_windows_command_script(executable) {
        let mut command = Command::new("cmd.exe");
        command.arg("/C").arg(executable).args(args);
        command
    } else {
        let mut command = Command::new(executable);
        command.args(args);
        command
    }
}

fn is_windows_command_script(path: &Path) -> bool {
    #[cfg(windows)]
    {
        path.extension()
            .and_then(|extension| extension.to_str())
            .map(|extension| {
                extension.eq_ignore_ascii_case("cmd") || extension.eq_ignore_ascii_case("bat")
            })
            .unwrap_or(false)
    }

    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

fn resolve_executable(program: &str) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.components().count() > 1 || path.extension().is_some() {
        return path.exists().then(|| path.to_path_buf());
    }

    let path_var = env::var_os("PATH")?;
    let candidates = executable_candidates(program);
    env::split_paths(&path_var)
        .flat_map(|dir| candidates.iter().map(move |candidate| dir.join(candidate)))
        .find(|candidate| candidate.is_file())
}

fn executable_candidates(program: &str) -> Vec<OsString> {
    #[cfg(windows)]
    {
        let pathext =
            env::var_os("PATHEXT").unwrap_or_else(|| OsString::from(".COM;.EXE;.BAT;.CMD"));
        let mut candidates: Vec<OsString> = pathext
            .to_string_lossy()
            .split(';')
            .filter(|ext| !ext.is_empty())
            .map(|ext| OsString::from(format!("{program}{ext}")))
            .collect();
        candidates.push(OsString::from(program));
        candidates
    }

    #[cfg(not(windows))]
    {
        vec![OsString::from(program)]
    }
}

fn command_start_failure(command: Vec<String>, cwd: String, error: io::Error) -> DiagnosticReport {
    let run_id = new_run_id();
    let executable = command.first().cloned().unwrap_or_default();

    DiagnosticReport {
        run_id: run_id.clone(),
        analyzer: "process".to_string(),
        command: command.join(" "),
        cwd,
        exit_code: None,
        scope: ProblemScope::External,
        verdict: Verdict::Infra,
        root: Some(RootCause {
            shape: format!("Command failed to start: {executable}"),
            file: None,
            line: None,
            confidence: Confidence::High,
        }),
        evidence: Evidence {
            summary: Some(error.to_string()),
            exception: None,
            stdout_excerpt: None,
            user_frame_chain: Vec::new(),
        },
        filtered: Filtered::default(),
        followups: vec![format!("lector query {} raw", run_id)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_start_failure_is_external_infra() {
        let report = command_start_failure(
            vec!["mvn".to_string(), "test".to_string()],
            "C:\\repo".to_string(),
            io::Error::new(io::ErrorKind::NotFound, "program not found"),
        );

        assert_eq!(report.analyzer, "process");
        assert!(matches!(report.scope, ProblemScope::External));
        assert!(matches!(report.verdict, Verdict::Infra));
        assert_eq!(
            report.root.unwrap().shape,
            "Command failed to start: mvn".to_string()
        );
    }

    #[test]
    fn executable_candidates_include_windows_cmd_shape() {
        let candidates = executable_candidates("mvn");
        assert!(candidates.iter().any(|candidate| candidate == "mvn"));

        #[cfg(windows)]
        {
            assert!(candidates
                .iter()
                .any(|candidate| candidate.to_string_lossy().eq_ignore_ascii_case("mvn.cmd")));
            assert!(candidates
                .last()
                .is_some_and(|candidate| candidate == "mvn"));
        }
    }
}
