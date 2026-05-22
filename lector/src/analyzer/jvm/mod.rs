mod classifier;
mod parser;
mod surefire;

use crate::analyzer::{Analyzer, CommandOutput};
use crate::report::{
    new_run_id, tail_chars, DiagnosticReport, Evidence, Filtered, DEFAULT_STDOUT_EXCERPT_CHARS,
    DEFAULT_USER_FRAME_LIMIT,
};

use self::classifier::{classify, success_summary};
use self::parser::{combined_output, parse_stack_frames};
use self::surefire::append_surefire_reports;

pub struct JvmAnalyzer;

impl Analyzer for JvmAnalyzer {
    fn name(&self) -> &'static str {
        "jvm"
    }

    fn analyze(&self, output: &CommandOutput) -> DiagnosticReport {
        let combined = combined_output(output);
        let analysis_text = append_surefire_reports(&output.cwd_path, &combined);
        let frames = parse_stack_frames(&analysis_text);
        let (user_frames, framework_frames): (Vec<_>, Vec<_>) =
            frames.into_iter().partition(|frame| frame.is_user_code());
        let finding = classify(output.exit_code, &analysis_text, user_frames.first());
        let run_id = new_run_id();

        DiagnosticReport {
            run_id: run_id.clone(),
            analyzer: self.name().to_string(),
            command: output.command.join(" "),
            cwd: output.cwd.clone(),
            exit_code: output.exit_code,
            scope: finding.scope,
            verdict: finding.verdict,
            root: finding.root,
            evidence: Evidence {
                summary: success_summary(&analysis_text).or(finding.summary),
                exception: finding.exception,
                stdout_excerpt: success_stdout_excerpt(output, finding.success),
                user_frame_chain: user_frames
                    .into_iter()
                    .take(DEFAULT_USER_FRAME_LIMIT)
                    .collect(),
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

fn success_stdout_excerpt(output: &CommandOutput, success: bool) -> Option<String> {
    if success && !output.stdout.trim().is_empty() {
        Some(tail_chars(&output.stdout, DEFAULT_STDOUT_EXCERPT_CHARS))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyzer::CommandOutput;
    use crate::report::{ProblemScope, Verdict};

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

    #[test]
    fn classifies_successful_build_as_passed() {
        let output = CommandOutput {
            command: vec![
                "mvn".to_string(),
                "clean".to_string(),
                "install".to_string(),
            ],
            cwd: "target-java-app".to_string(),
            cwd_path: std::path::PathBuf::from("target-java-app"),
            exit_code: Some(0),
            stdout: r#"
[INFO] Tests run: 2, Failures: 0, Errors: 0, Skipped: 0
[INFO] BUILD SUCCESS
"#
            .to_string(),
            stderr: String::new(),
        };

        let report = JvmAnalyzer.analyze(&output);

        assert!(matches!(report.scope, ProblemScope::None));
        assert!(matches!(report.verdict, Verdict::Passed));
        assert_eq!(
            report.evidence.summary,
            Some("[INFO] Tests run: 2, Failures: 0, Errors: 0, Skipped: 0".to_string())
        );
        assert!(report
            .evidence
            .stdout_excerpt
            .as_deref()
            .is_some_and(|excerpt| excerpt.contains("BUILD SUCCESS")));
    }

    #[test]
    fn infers_success_from_piped_maven_output() {
        let output = CommandOutput {
            command: vec!["<stdin>".to_string()],
            cwd: "target-java-app".to_string(),
            cwd_path: std::path::PathBuf::from("target-java-app"),
            exit_code: None,
            stdout: r#"
[INFO] Tests run: 2, Failures: 0, Errors: 0, Skipped: 0
[INFO] BUILD SUCCESS
"#
            .to_string(),
            stderr: String::new(),
        };

        let report = JvmAnalyzer.analyze(&output);

        assert!(matches!(report.scope, ProblemScope::None));
        assert!(matches!(report.verdict, Verdict::Passed));
        assert!(report.evidence.stdout_excerpt.is_some());
    }
}
