use serde::Serialize;
use serde_json::Value;

use crate::report::DiagnosticReport;

#[derive(Debug, Serialize)]
#[serde(tag = "kind")]
#[serde(rename_all = "snake_case")]
pub enum OutputEvent {
    Beacon(Beacon),
    Final { report: DiagnosticReport },
}

#[derive(Debug, Clone, Serialize)]
pub struct Beacon {
    pub run_id: String,
    pub seq: u64,
    pub time_ms: u128,
    #[serde(rename = "type")]
    pub event_type: String,
    pub severity: Severity,
    pub summary: String,
    pub data: Value,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

impl OutputEvent {
    pub fn beacon(beacon: Beacon) -> Self {
        Self::Beacon(beacon)
    }

    pub fn final_report(report: DiagnosticReport) -> Self {
        Self::Final { report }
    }
}
