use serde::Serialize;
use uuid::Uuid;

pub const DEFAULT_STDOUT_EXCERPT_CHARS: usize = 4000;
pub const DEFAULT_USER_FRAME_LIMIT: usize = 8;

#[derive(Debug, Serialize)]
pub struct DiagnosticReport {
    pub run_id: String,
    pub analyzer: String,
    pub command: String,
    pub cwd: String,
    pub exit_code: Option<i32>,
    pub scope: ProblemScope,
    pub verdict: Verdict,
    pub root: Option<RootCause>,
    pub evidence: Evidence,
    pub filtered: Filtered,
    pub followups: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum ProblemScope {
    Internal,
    External,
    None,
    Unknown,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum Verdict {
    Passed,
    New,
    Infra,
    Unknown,
}

#[derive(Debug, Serialize)]
pub struct RootCause {
    pub shape: String,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub confidence: Confidence,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    High,
    Guess,
}

#[derive(Debug, Default, Serialize)]
pub struct Evidence {
    pub summary: Option<String>,
    pub exception: Option<String>,
    pub stdout_excerpt: Option<String>,
    pub user_frame_chain: Vec<StackFrame>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StackFrame {
    pub class: String,
    pub method: String,
    pub file: Option<String>,
    pub line: Option<u32>,
}

#[derive(Debug, Default, Serialize)]
pub struct Filtered {
    pub framework_frames: usize,
    pub raw_bytes: usize,
}

pub fn new_run_id() -> String {
    format!(
        "r_{}",
        Uuid::new_v4()
            .simple()
            .to_string()
            .chars()
            .take(8)
            .collect::<String>()
    )
}

pub fn tail_chars(value: &str, max_chars: usize) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= max_chars {
        value.to_string()
    } else {
        chars[chars.len() - max_chars..].iter().collect()
    }
}
