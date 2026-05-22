use regex::Regex;
use std::fs;
use std::path::Path;
use uuid::Uuid;

use crate::analyzer::{Analyzer, CommandOutput};
use crate::report::{
    Confidence, DiagnosticReport, Evidence, Filtered, ProblemScope, RootCause, StackFrame, Verdict,
};

pub struct JvmAnalyzer;

impl Analyzer for JvmAnalyzer {
    fn name(&self) -> &'static str {
        "jvm"
    }

    fn analyze(&self, output: &CommandOutput) -> DiagnosticReport {
        let combined = combined_output(output);
        let report_output = surefire_report_output(&output.cwd_path, &combined);
        let analysis_text = if let Some(report_output) = report_output {
            format!("{combined}\n{report_output}")
        } else {
            combined.clone()
        };
        let frames = parse_stack_frames(&analysis_text);
        let (user_frames, framework_frames): (Vec<_>, Vec<_>) =
            frames.into_iter().partition(|frame| is_user_frame(frame));
        let exception = parse_exception(&analysis_text);
        let assertion = parse_assertion_summary(&analysis_text);
        let external_failure = parse_external_failure(&analysis_text);
        let root_frame = user_frames.first().cloned();
        let root = root_cause(
            exception.as_deref(),
            assertion.as_deref(),
            external_failure.as_deref(),
            root_frame.as_ref(),
        );
        let verdict = if external_failure.is_some() {
            Verdict::Infra
        } else if output.exit_code == Some(0) {
            Verdict::Unknown
        } else if root.is_some() {
            Verdict::New
        } else {
            Verdict::Infra
        };
        let scope = if external_failure.is_some() {
            ProblemScope::External
        } else if root.is_some() {
            ProblemScope::Internal
        } else if output.exit_code == Some(0) {
            ProblemScope::Unknown
        } else {
            ProblemScope::External
        };
        let run_id = format!(
            "r_{}",
            Uuid::new_v4()
                .simple()
                .to_string()
                .chars()
                .take(8)
                .collect::<String>()
        );

        DiagnosticReport {
            run_id: run_id.clone(),
            analyzer: self.name().to_string(),
            command: output.command.join(" "),
            cwd: output.cwd.clone(),
            exit_code: output.exit_code,
            scope,
            verdict,
            root,
            evidence: Evidence {
                summary: assertion.or(external_failure),
                exception,
                user_frame_chain: user_frames.into_iter().take(8).collect(),
            },
            filtered: Filtered {
                framework_frames: framework_frames.len(),
                raw_bytes: analysis_text.len(),
            },
            followups: vec![
                format!("lector query {} full_stack", run_id),
                format!("lector query {} raw", run_id),
            ],
        }
    }
}

fn combined_output(output: &CommandOutput) -> String {
    format!("{}\n{}", output.stdout, output.stderr)
}

fn surefire_report_output(cwd: &Path, output: &str) -> Option<String> {
    if !output.contains("surefire-reports") {
        return None;
    }

    let report_dir = cwd.join("target").join("surefire-reports");
    let entries = fs::read_dir(report_dir).ok()?;
    let mut reports: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("txt"))
        .filter_map(|path| fs::read_to_string(path).ok())
        .collect();

    reports.sort();
    (!reports.is_empty()).then(|| reports.join("\n"))
}

fn parse_external_failure(output: &str) -> Option<String> {
    output
        .lines()
        .find(|line| {
            line.contains("could not be resolved")
                || line.contains("Could not resolve")
                || line.contains("Could not transfer artifact")
                || line.contains("Permission denied: getsockopt")
                || line.contains("Unknown host")
                || line.contains("Connection timed out")
        })
        .map(|line| line.trim_start_matches("[ERROR]").trim().to_string())
}

fn parse_exception(output: &str) -> Option<String> {
    let re = Regex::new(r"(?m)^(?:Caused by:\s*)?([A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*)*(?:Exception|Error))(?::\s*(.*))?$").ok()?;
    re.captures_iter(output).last().map(|captures| {
        let class = captures.get(1).map(|m| m.as_str()).unwrap_or_default();
        let message = captures
            .get(2)
            .map(|m| m.as_str().trim())
            .unwrap_or_default();
        if message.is_empty() {
            class.to_string()
        } else {
            format!("{class}: {message}")
        }
    })
}

fn parse_assertion_summary(output: &str) -> Option<String> {
    output
        .lines()
        .find(|line| {
            line.contains("org.opentest4j.AssertionFailedError")
                || line.contains("java.lang.AssertionError")
                || line.contains("expected:")
                || line.contains("Expected")
        })
        .map(|line| line.trim().to_string())
}

fn parse_stack_frames(output: &str) -> Vec<StackFrame> {
    let re = Regex::new(
        r"^\s*at\s+([A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*)*)\.([A-Za-z_$][\w$<>]*)\(([^():]+)(?::(\d+))?\)",
    )
    .expect("valid JVM stack frame regex");

    output
        .lines()
        .filter_map(|line| {
            let captures = re.captures(line)?;
            Some(StackFrame {
                class: captures.get(1)?.as_str().to_string(),
                method: captures.get(2)?.as_str().to_string(),
                file: captures.get(3).map(|m| m.as_str().to_string()),
                line: captures.get(4).and_then(|m| m.as_str().parse::<u32>().ok()),
            })
        })
        .collect()
}

fn is_user_frame(frame: &StackFrame) -> bool {
    !is_framework_class(&frame.class)
}

fn is_framework_class(class: &str) -> bool {
    let prefixes = [
        "java.",
        "javax.",
        "jdk.",
        "sun.",
        "org.junit.",
        "org.apache.maven.",
        "org.gradle.",
        "org.springframework.",
        "org.mockito.",
        "org.opentest4j.",
    ];
    prefixes.iter().any(|prefix| class.starts_with(prefix))
}

fn root_cause(
    exception: Option<&str>,
    assertion: Option<&str>,
    external_failure: Option<&str>,
    root_frame: Option<&StackFrame>,
) -> Option<RootCause> {
    let shape = if let Some(external_failure) = external_failure {
        classify_external_failure(external_failure)
    } else if assertion.is_some() {
        "JUnit assertion failure".to_string()
    } else if let Some(exception) = exception {
        classify_exception(exception)
    } else {
        return None;
    };

    Some(RootCause {
        shape,
        file: root_frame.and_then(|frame| frame.file.clone()),
        line: root_frame.and_then(|frame| frame.line),
        confidence: if root_frame.is_some() || external_failure.is_some() {
            Confidence::High
        } else {
            Confidence::Guess
        },
    })
}

fn classify_external_failure(failure: &str) -> String {
    if failure.contains("Could not transfer artifact") || failure.contains("could not be resolved")
    {
        "Maven artifact resolution failed".to_string()
    } else {
        failure.to_string()
    }
}

fn classify_exception(exception: &str) -> String {
    if exception.contains("NullPointerException") {
        "NullPointerException in user code".to_string()
    } else if exception.contains("LazyInitializationException") {
        "Hibernate LazyInitializationException".to_string()
    } else if exception.contains("BeanCreationException") {
        "Spring BeanCreationException".to_string()
    } else if exception.contains("NoSuchMethodError") {
        "Classpath NoSuchMethodError".to_string()
    } else if exception.contains("OutOfMemoryError") {
        "JVM OutOfMemoryError".to_string()
    } else {
        exception.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyzer::CommandOutput;

    #[test]
    fn finds_user_root_for_npe() {
        let output = CommandOutput {
            command: vec!["mvn".to_string(), "test".to_string()],
            cwd: "target-java-app".to_string(),
            cwd_path: std::path::PathBuf::from("target-java-app"),
            exit_code: Some(1),
            stdout: String::new(),
            stderr: r#"
java.lang.NullPointerException: Cannot invoke "String.length()" because "name" is null
    at com.acme.lector.GreetingService.greet(GreetingService.java:11)
    at com.acme.lector.GreetingServiceTest.nullNameFails(GreetingServiceTest.java:18)
    at org.junit.jupiter.engine.execution.MethodInvocation.proceed(MethodInvocation.java:60)
"#
            .to_string(),
        };

        let report = JvmAnalyzer.analyze(&output);

        assert_eq!(report.analyzer, "jvm");
        assert!(matches!(report.scope, ProblemScope::Internal));
        assert_eq!(report.root.unwrap().line, Some(11));
        assert_eq!(report.evidence.user_frame_chain.len(), 2);
        assert_eq!(report.filtered.framework_frames, 1);
    }

    #[test]
    fn classifies_maven_resolution_failure_as_external() {
        let output = CommandOutput {
            command: vec!["mvn".to_string(), "test".to_string()],
            cwd: "target-java-app".to_string(),
            cwd_path: std::path::PathBuf::from("target-java-app"),
            exit_code: Some(1),
            stdout: r#"
[ERROR] Plugin org.apache.maven.plugins:maven-resources-plugin:3.4.0 or one of its dependencies could not be resolved:
[ERROR] Could not transfer artifact org.apache.maven.plugins:maven-resources-plugin:pom:3.4.0 from/to central (https://repo.maven.apache.org/maven2): Permission denied: getsockopt
"#
            .to_string(),
            stderr: String::new(),
        };

        let report = JvmAnalyzer.analyze(&output);

        assert!(matches!(report.scope, ProblemScope::External));
        assert!(matches!(report.verdict, Verdict::Infra));
        assert_eq!(
            report.root.unwrap().shape,
            "Maven artifact resolution failed".to_string()
        );
    }
}
