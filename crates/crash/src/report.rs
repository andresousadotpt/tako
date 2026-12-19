use std::path::Path;

use time::OffsetDateTime;
use time::macros::format_description;

use crate::program::Program;
use crate::scrub::scrub;

const PROGRAM_LABEL: &str = "Program";
const TAKO_VERSION_LABEL: &str = "tako version";
const MACOS_VERSION_LABEL: &str = "macOS version";
const TIME_LABEL: &str = "Time";
const UNKNOWN: &str = "unknown";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrashReport {
    pub program: String,
    pub tako_version: String,
    pub macos_version: String,
    pub time: String,
    pub trace: String,
}

impl CrashReport {
    pub fn new(program: Program, trace: String) -> CrashReport {
        CrashReport {
            program: program.name().to_string(),
            tako_version: tako_protocol::VERSION.to_string(),
            macos_version: tako_platform::system::os_version()
                .unwrap_or_else(|| UNKNOWN.to_string()),
            time: utc_time(OffsetDateTime::now_utc()),
            trace,
        }
    }

    pub fn scrubbed(self, known_values: &[String], user_home: Option<&Path>) -> CrashReport {
        let clean = |text: String| scrub(&text, known_values, user_home);
        CrashReport {
            program: clean(self.program),
            tako_version: clean(self.tako_version),
            macos_version: clean(self.macos_version),
            time: clean(self.time),
            trace: clean(self.trace),
        }
    }

    pub fn to_text(&self) -> String {
        format!(
            "{PROGRAM_LABEL}: {}\n{TAKO_VERSION_LABEL}: {}\n{MACOS_VERSION_LABEL}: {}\n{TIME_LABEL}: {}\n\n{}",
            self.program, self.tako_version, self.macos_version, self.time, self.trace
        )
    }

    pub fn parse(text: &str) -> Option<CrashReport> {
        let (header, trace) = text.split_once("\n\n")?;
        let field = |label: &str| header_field(header, label);
        Some(CrashReport {
            program: field(PROGRAM_LABEL)?,
            tako_version: field(TAKO_VERSION_LABEL)?,
            macos_version: field(MACOS_VERSION_LABEL)?,
            time: field(TIME_LABEL)?,
            trace: trace.to_string(),
        })
    }

    pub fn file_stem(&self) -> String {
        format!(
            "{}-{}",
            self.time.replace(':', "-"),
            self.program.to_lowercase()
        )
    }
}

fn header_field(header: &str, label: &str) -> Option<String> {
    header.lines().find_map(|line| {
        let (name, value) = line.split_once(": ")?;
        (name == label).then(|| value.to_string())
    })
}

fn utc_time(now: OffsetDateTime) -> String {
    let format = format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z");
    now.format(&format).unwrap_or_else(|_| UNKNOWN.to_string())
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn sample_report() -> CrashReport {
        CrashReport {
            program: "takod".to_string(),
            tako_version: "0.1.0".to_string(),
            macos_version: "15.2".to_string(),
            time: "2026-12-19T00:53:53Z".to_string(),
            trace: "Thread 'main' panicked at src/main.rs:3:5:\nboom\n\nStack trace:\n   0: main\n"
                .to_string(),
        }
    }

    #[test]
    fn text_starts_with_the_header() {
        let text = sample_report().to_text();
        assert!(text.starts_with(
            "Program: takod\ntako version: 0.1.0\nmacOS version: 15.2\nTime: 2026-12-19T00:53:53Z\n\nThread 'main'"
        ));
    }

    #[test]
    fn parse_reads_back_the_text() {
        let report = sample_report();
        assert_eq!(CrashReport::parse(&report.to_text()), Some(report));
    }

    #[test]
    fn parse_refuses_text_with_no_header() {
        assert_eq!(CrashReport::parse("just a trace"), None);
        assert_eq!(CrashReport::parse("Program: takod\n\ntrace"), None);
    }

    #[test]
    fn the_file_stem_has_the_time_and_the_program() {
        let mut report = sample_report();
        assert_eq!(report.file_stem(), "2026-12-19T00-53-53Z-takod");
        report.program = Program::Cli.name().to_string();
        assert_eq!(report.file_stem(), "2026-12-19T00-53-53Z-cli");
    }

    #[test]
    fn time_is_utc_to_the_second() {
        let time = datetime!(2026-12-19 00:53:53.250 UTC);
        assert_eq!(utc_time(time), "2026-12-19T00:53:53Z");
    }

    #[test]
    fn a_new_report_records_the_program_and_versions() {
        let report = CrashReport::new(Program::App, "trace".to_string());
        assert_eq!(report.program, "app");
        assert_eq!(report.tako_version, tako_protocol::VERSION);
        assert!(!report.macos_version.is_empty());
        assert!(report.time.ends_with('Z'));
    }
}
