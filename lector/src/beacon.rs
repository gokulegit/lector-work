use std::time::Instant;

use regex::Regex;
use serde_json::{json, Value};

use crate::event::{Beacon, Severity};
use crate::report::StackFrame;

pub struct BeaconEmitter {
    run_id: String,
    started_at: Instant,
    seq: u64,
}

impl BeaconEmitter {
    pub fn new(run_id: impl Into<String>) -> Self {
        Self {
            run_id: run_id.into(),
            started_at: Instant::now(),
            seq: 0,
        }
    }

    pub fn emit(
        &mut self,
        event_type: impl Into<String>,
        severity: Severity,
        summary: impl Into<String>,
        data: Value,
    ) -> Beacon {
        self.seq += 1;
        Beacon {
            run_id: self.run_id.clone(),
            seq: self.seq,
            time_ms: self.started_at.elapsed().as_millis(),
            event_type: event_type.into(),
            severity,
            summary: summary.into(),
            data,
        }
    }
}

#[derive(Default)]
pub struct BeaconDetector {
    first_failure_seen: bool,
    pending_failure: Option<String>,
}

impl BeaconDetector {
    pub fn observe_line(&mut self, line: &str, emitter: &mut BeaconEmitter) -> Vec<Beacon> {
        let mut beacons = Vec::new();

        if let Some(beacon) = self.detect_build_phase(line, emitter) {
            beacons.push(beacon);
        }

        if let Some(beacon) = self.detect_test_progress(line, emitter) {
            beacons.push(beacon);
        }

        if let Some(beacon) = self.detect_failure(line, emitter) {
            beacons.push(beacon);
        }

        beacons
    }

    fn detect_build_phase(&self, line: &str, emitter: &mut BeaconEmitter) -> Option<Beacon> {
        let phase = if line.contains("maven-compiler-plugin") {
            Some("compile")
        } else if line.contains("maven-surefire-plugin") {
            Some("test")
        } else if line.contains("BUILD SUCCESS") {
            Some("success")
        } else if line.contains("BUILD FAILURE") {
            Some("failure")
        } else {
            None
        }?;

        let severity = if phase == "failure" {
            Severity::Error
        } else {
            Severity::Info
        };
        Some(emitter.emit(
            "build.phase",
            severity,
            format!("Build phase: {phase}"),
            json!({ "phase": phase }),
        ))
    }

    fn detect_test_progress(&self, line: &str, emitter: &mut BeaconEmitter) -> Option<Beacon> {
        if !line.contains("Tests run:") {
            return None;
        }

        Some(emitter.emit(
            "tests.progress",
            Severity::Info,
            line.trim().to_string(),
            json!({ "line": line.trim() }),
        ))
    }

    fn detect_failure(&mut self, line: &str, emitter: &mut BeaconEmitter) -> Option<Beacon> {
        if let Some(summary) = self.pending_failure.take() {
            if let Some(frame) = parse_stack_frame(line) {
                return Some(self.failure_beacon(
                    emitter,
                    "failure.first_seen",
                    summary,
                    json!({
                        "file": frame.file,
                        "line": frame.line,
                        "class": frame.class,
                        "method": frame.method,
                        "confidence": "high"
                    }),
                ));
            }
        }

        if self.first_failure_seen {
            return None;
        }

        let trimmed = line.trim();
        if is_exception_line(trimmed) || is_assertion_line(trimmed) {
            self.pending_failure = Some(classify_failure_summary(trimmed));
        }

        None
    }

    fn failure_beacon(
        &mut self,
        emitter: &mut BeaconEmitter,
        event_type: &str,
        summary: String,
        data: Value,
    ) -> Beacon {
        self.first_failure_seen = true;
        emitter.emit(event_type, Severity::Error, summary, data)
    }
}

fn is_exception_line(line: &str) -> bool {
    line.contains("Exception") || line.contains("Error")
}

fn is_assertion_line(line: &str) -> bool {
    line.contains("AssertionFailedError")
        || line.contains("AssertionError")
        || line.contains("expected:")
        || line.contains("Expected")
}

fn classify_failure_summary(line: &str) -> String {
    if line.contains("NullPointerException") {
        "NullPointerException in user code".to_string()
    } else if line.contains("Assertion") || line.contains("expected:") {
        "Test assertion failure".to_string()
    } else {
        line.to_string()
    }
}

fn parse_stack_frame(line: &str) -> Option<StackFrame> {
    let re = Regex::new(
        r"^\s*at\s+([A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*)*)\.([A-Za-z_$][\w$<>]*)\(([^():]+)(?::(\d+))?\)",
    )
    .ok()?;
    let captures = re.captures(line)?;
    Some(StackFrame {
        class: captures.get(1)?.as_str().to_string(),
        method: captures.get(2)?.as_str().to_string(),
        file: captures.get(3).map(|m| m.as_str().to_string()),
        line: captures.get(4).and_then(|m| m.as_str().parse::<u32>().ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_failure_beacon_after_exception_and_user_frame() {
        let mut detector = BeaconDetector::default();
        let mut emitter = BeaconEmitter::new("r_test");

        assert!(detector
            .observe_line(
                "java.lang.NullPointerException: Cannot invoke",
                &mut emitter
            )
            .is_empty());
        let beacons = detector.observe_line(
            "    at com.acme.lector.GreetingService.greet(GreetingService.java:5)",
            &mut emitter,
        );

        assert_eq!(beacons.len(), 1);
        assert_eq!(beacons[0].event_type, "failure.first_seen");
        assert_eq!(beacons[0].summary, "NullPointerException in user code");
        assert_eq!(beacons[0].data["file"], "GreetingService.java");
        assert_eq!(beacons[0].data["line"], 5);
    }

    #[test]
    fn emits_success_phase_beacon() {
        let mut detector = BeaconDetector::default();
        let mut emitter = BeaconEmitter::new("r_test");
        let beacons = detector.observe_line("[INFO] BUILD SUCCESS", &mut emitter);

        assert_eq!(beacons.len(), 1);
        assert_eq!(beacons[0].event_type, "build.phase");
        assert_eq!(beacons[0].data["phase"], "success");
    }
}
