pub mod jvm;

use crate::report::DiagnosticReport;

#[derive(Debug)]
pub struct CommandOutput {
    pub command: Vec<String>,
    pub cwd: String,
    pub cwd_path: std::path::PathBuf,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

pub trait Analyzer {
    fn name(&self) -> &'static str;
    fn analyze(&self, output: &CommandOutput) -> DiagnosticReport;
}

pub fn select(explicit: Option<&str>, command: &[String]) -> Box<dyn Analyzer> {
    let analyzer = explicit
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| detect(command));

    match analyzer.as_str() {
        "jvm" | "maven" | "gradle" => Box::new(jvm::JvmAnalyzer),
        _ => Box::new(jvm::JvmAnalyzer),
    }
}

fn detect(command: &[String]) -> String {
    let executable = command
        .first()
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();

    if executable.contains("mvn")
        || executable.contains("gradle")
        || executable.contains("java")
        || executable.contains("junit")
    {
        "jvm".to_string()
    } else {
        "jvm".to_string()
    }
}
