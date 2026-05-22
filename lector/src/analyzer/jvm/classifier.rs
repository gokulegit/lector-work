use regex::Regex;

use crate::report::{Confidence, ProblemScope, RootCause, StackFrame, Verdict};

pub struct Finding {
    pub success: bool,
    pub scope: ProblemScope,
    pub verdict: Verdict,
    pub root: Option<RootCause>,
    pub summary: Option<String>,
    pub exception: Option<String>,
}

pub fn classify(exit_code: Option<i32>, output: &str, root_frame: Option<&StackFrame>) -> Finding {
    let exception = parse_exception(output);
    let assertion = parse_assertion_summary(output);
    let external_failure = parse_external_failure(output);
    let success = is_success(exit_code, output);
    let root = root_cause(
        exception.as_deref(),
        assertion.as_deref(),
        external_failure.as_deref(),
        root_frame,
    );

    Finding {
        success,
        scope: scope(success, external_failure.as_ref(), root.as_ref()),
        verdict: verdict(success, external_failure.as_ref(), root.as_ref()),
        root,
        summary: assertion.or(external_failure),
        exception,
    }
}

pub fn success_summary(output: &str) -> Option<String> {
    if output.contains("BUILD SUCCESS") {
        return output
            .lines()
            .find(|line| line.contains("Tests run:"))
            .map(|line| line.trim().to_string())
            .or_else(|| Some("BUILD SUCCESS".to_string()));
    }

    None
}

fn scope(
    success: bool,
    external_failure: Option<&String>,
    root: Option<&RootCause>,
) -> ProblemScope {
    if success {
        ProblemScope::None
    } else if external_failure.is_some() {
        ProblemScope::External
    } else if root.is_some() {
        ProblemScope::Internal
    } else {
        ProblemScope::External
    }
}

fn verdict(success: bool, external_failure: Option<&String>, root: Option<&RootCause>) -> Verdict {
    if success {
        Verdict::Passed
    } else if external_failure.is_some() {
        Verdict::Infra
    } else if root.is_some() {
        Verdict::New
    } else {
        Verdict::Infra
    }
}

fn is_success(exit_code: Option<i32>, output: &str) -> bool {
    exit_code == Some(0) || output.contains("BUILD SUCCESS")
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
