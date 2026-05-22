use serde::Serialize;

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
pub enum ProblemScope {
    Internal,
    External,
    Unknown,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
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
