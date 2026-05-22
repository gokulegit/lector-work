use std::fs;
use std::path::Path;

pub fn append_surefire_reports(cwd: &Path, output: &str) -> String {
    surefire_report_output(cwd, output)
        .map(|report_output| format!("{output}\n{report_output}"))
        .unwrap_or_else(|| output.to_string())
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
