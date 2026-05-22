use std::env;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};
use uuid::Uuid;

use crate::analyzer::{self, CommandOutput};
use crate::cli::RunArgs;
use crate::report::{
    Confidence, DiagnosticReport, Evidence, Filtered, ProblemScope, RootCause, Verdict,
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
    let run_id = format!(
        "r_{}",
        Uuid::new_v4()
            .simple()
            .to_string()
            .chars()
            .take(8)
            .collect::<String>()
    );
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
