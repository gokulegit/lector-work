use regex::Regex;

use crate::analyzer::CommandOutput;
use crate::report::StackFrame;

const FRAMEWORK_CLASS_PREFIXES: &[&str] = &[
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

pub fn combined_output(output: &CommandOutput) -> String {
    format!("{}\n{}", output.stdout, output.stderr)
}

pub fn parse_stack_frames(output: &str) -> Vec<StackFrame> {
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

impl StackFrame {
    pub fn is_user_code(&self) -> bool {
        !FRAMEWORK_CLASS_PREFIXES
            .iter()
            .any(|prefix| self.class.starts_with(prefix))
    }
}
