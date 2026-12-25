use std::path::PathBuf;
use std::time::Duration;

use tako_protocol::storage::RepoId;
use time::OffsetDateTime;
use time::format_description::StaticFormatDescription;
use time::macros::format_description;

pub const LOG_LINES: usize = 40;
pub const LOG_BYTES: usize = 8 * 1024;

const SEPARATOR: &str = " · ";
const SHORTEST_FENCE: usize = 3;
const WHEN: StaticFormatDescription = format_description!(
    "[weekday repr:short] [day padding:none] [month repr:short] [year] at [hour]:[minute]"
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorReport {
    pub headline: String,
    pub what: String,
    pub at: OffsetDateTime,
    pub command: Option<String>,
    pub exit_code: Option<i32>,
    pub duration: Option<Duration>,
    pub message: String,
    pub folder: Option<PathBuf>,
    pub repo: Option<RepoId>,
    pub branch: Option<String>,
    pub files: Vec<String>,
    pub steps: Vec<String>,
    pub versions: Vec<String>,
    pub output: String,
}

pub fn render(report: &ErrorReport) -> String {
    let facts = [
        Some(what_failed(report)),
        fact("Command", command(report)),
        fact("Error", Some(report.message.clone())),
        fact("Folder", place(report)),
        fact("Files", Some(report.files.join(", "))),
        fact("Steps before", Some(report.steps.join(SEPARATOR))),
        fact("Versions", Some(report.versions.join(SEPARATOR))),
    ];
    let facts: Vec<String> = facts.into_iter().flatten().collect();
    let message = format!(
        "**{}** Please find the cause and fix it.\n\n{}",
        report.headline,
        facts.join("\n")
    );
    match log(&report.output) {
        Some(log) => format!("{message}\n\n{log}"),
        None => message,
    }
}

fn fact(name: &str, value: Option<String>) -> Option<String> {
    value
        .filter(|value| !value.trim().is_empty())
        .map(|value| format!("{name}: {}", value.trim()))
}

fn what_failed(report: &ErrorReport) -> String {
    match report.at.format(WHEN) {
        Ok(when) => format!("What failed: {}, on {when}", report.what),
        Err(_) => format!("What failed: {}", report.what),
    }
}

fn command(report: &ErrorReport) -> Option<String> {
    let mut text = report.command.clone()?;
    if let Some(exit_code) = report.exit_code {
        text.push_str(&format!(", exit code {exit_code}"));
    }
    if let Some(duration) = report.duration {
        text.push_str(&format!(" after {}s", duration.as_secs()));
    }
    Some(text)
}

fn place(report: &ErrorReport) -> Option<String> {
    let folder = report.folder.as_ref()?;
    let repo = report
        .repo
        .as_ref()
        .and_then(short_name)
        .map(|name| format!("repo {name}"));
    let branch = report
        .branch
        .as_ref()
        .map(|branch| format!("branch {branch}"));
    let parts: Vec<String> = [Some(folder.display().to_string()), repo, branch]
        .into_iter()
        .flatten()
        .collect();
    Some(parts.join(SEPARATOR))
}

fn short_name(repo: &RepoId) -> Option<&str> {
    let (_, name) = repo.0.rsplit_once('/')?;
    (!repo.has_no_name()).then_some(name)
}

fn log(output: &str) -> Option<String> {
    let shown = last_lines(output.trim_end());
    if shown.trim().is_empty() {
        return None;
    }
    let count = shown.lines().count();
    let lines = if count == 1 { "line" } else { "lines" };
    let fence = "`".repeat(longest_backtick_run(shown).max(SHORTEST_FENCE - 1) + 1);
    Some(format!(
        "Log (last {count} {lines}):\n{fence}text\n{shown}\n{fence}"
    ))
}

fn last_lines(output: &str) -> &str {
    let mut starts: Vec<usize> = std::iter::once(0)
        .chain(output.match_indices('\n').map(|(index, _)| index + 1))
        .collect();
    starts.drain(..starts.len().saturating_sub(LOG_LINES));
    let fits = |start: &&usize| output.len() - **start <= LOG_BYTES;
    match starts.iter().find(fits) {
        Some(start) => &output[*start..],
        None => last_bytes(output),
    }
}

fn last_bytes(output: &str) -> &str {
    let mut start = output.len().saturating_sub(LOG_BYTES);
    while !output.is_char_boundary(start) {
        start += 1;
    }
    &output[start..]
}

fn longest_backtick_run(text: &str) -> usize {
    text.split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tako_crash::hide_home;
    use time::macros::datetime;

    use super::*;

    const SCHEDULE_OUTPUT: &str = "$ pnpm test sync
> sync-service@1.4.0 test
SYNC_API_TOKEN=[REDACTED]
 ✓ src/queue.test.ts (12 tests)
 ✗ src/retry.test.ts > retries after a timeout
   AssertionError: expected 3 calls, got 1
 Tests  1 failed | 41 passed
exit 1
";

    const SCHEDULE_MESSAGE: &str = r#"**The schedule “Nightly sync tests” failed.** Please find the cause and fix it.

What failed: the schedule “Nightly sync tests”, on Mon 14 Dec 2026 at 09:00
Command: pnpm test sync, exit code 1 after 38s
Error: FAIL src/retry.test.ts > retries after a timeout
Folder: ~/code/sync-service · repo sync-service · branch main
Files: src/retry.ts, src/retry.test.ts
Steps before: the runs on Sun 13 Dec and Sat 12 Dec passed. src/retry.ts changed since.
Versions: tako 0.4.0 · Claude Code 2.1.0 · macOS 26.1

Log (last 8 lines):
```text
$ pnpm test sync
> sync-service@1.4.0 test
SYNC_API_TOKEN=[REDACTED]
 ✓ src/queue.test.ts (12 tests)
 ✗ src/retry.test.ts > retries after a timeout
   AssertionError: expected 3 calls, got 1
 Tests  1 failed | 41 passed
exit 1
```"#;

    const ARM_MESSAGE: &str =
        "**The arm “claude-code-1” failed.** Please find the cause and fix it.

What failed: the arm claude-code-1 in the session sync-service, on Mon 21 Dec 2026 at 10:42
Error: The agent quit.
Folder: ~/code/sync-service · repo sync-service · branch tako/sync-service/claude-code-1
Steps before: Read src/retry.ts · Edit src/retry.ts · Run pnpm test sync
Versions: tako 0.4.0 · Claude Code 2.1.0 · macOS 26.1

Log (last 2 lines):
```text
node: --experimental-vm-modules is not allowed in NODE_OPTIONS
exit 9
```";

    fn texts(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    fn arm_report() -> ErrorReport {
        ErrorReport {
            headline: "The arm “claude-code-1” failed.".to_string(),
            what: "the arm claude-code-1 in the session sync-service".to_string(),
            at: datetime!(2026-12-21 10:42:31 +1),
            command: None,
            exit_code: None,
            duration: None,
            message: "The agent quit.".to_string(),
            folder: Some(PathBuf::from("/Users/example/code/sync-service")),
            repo: Some(RepoId("github.com/acme/sync-service".to_string())),
            branch: Some("tako/sync-service/claude-code-1".to_string()),
            files: Vec::new(),
            steps: texts(&[
                "Read src/retry.ts",
                "Edit src/retry.ts",
                "Run pnpm test sync",
            ]),
            versions: texts(&["tako 0.4.0", "Claude Code 2.1.0", "macOS 26.1"]),
            output: "node: --experimental-vm-modules is not allowed in NODE_OPTIONS\nexit 9\n"
                .to_string(),
        }
    }

    fn schedule_report() -> ErrorReport {
        ErrorReport {
            headline: "The schedule “Nightly sync tests” failed.".to_string(),
            what: "the schedule “Nightly sync tests”".to_string(),
            at: datetime!(2026-12-14 09:00 +0),
            command: Some("pnpm test sync".to_string()),
            exit_code: Some(1),
            duration: Some(Duration::from_secs(38)),
            message: "FAIL src/retry.test.ts > retries after a timeout".to_string(),
            branch: Some("main".to_string()),
            files: texts(&["src/retry.ts", "src/retry.test.ts"]),
            steps: texts(&[
                "the runs on Sun 13 Dec and Sat 12 Dec passed. src/retry.ts changed since.",
            ]),
            output: SCHEDULE_OUTPUT.to_string(),
            ..arm_report()
        }
    }

    fn rendered(report: &ErrorReport) -> String {
        hide_home(&render(report), Some(Path::new("/Users/example")))
    }

    fn log_of(output: String) -> String {
        let report = ErrorReport {
            output,
            ..arm_report()
        };
        let text = render(&report);
        text.split_once("Log (").unwrap().1.to_string()
    }

    #[test]
    fn a_failed_schedule_renders_like_the_tdd() {
        assert_eq!(rendered(&schedule_report()), SCHEDULE_MESSAGE);
    }

    #[test]
    fn a_failed_arm_renders_like_the_tdd() {
        assert_eq!(rendered(&arm_report()), ARM_MESSAGE);
    }

    #[test]
    fn a_missing_fact_leaves_its_line_out() {
        let report = ErrorReport {
            message: String::new(),
            folder: None,
            steps: Vec::new(),
            versions: texts(&["tako 0.4.0"]),
            output: String::new(),
            ..arm_report()
        };
        assert_eq!(
            render(&report),
            "**The arm “claude-code-1” failed.** Please find the cause and fix it.\n\nWhat failed: the arm claude-code-1 in the session sync-service, on Mon 21 Dec 2026 at 10:42\nVersions: tako 0.4.0"
        );
    }

    #[test]
    fn a_repo_with_no_remote_and_a_plain_folder_have_no_name() {
        for id in ["local/9f2c1e0", "folder/9f2c1e0"] {
            let report = ErrorReport {
                repo: Some(RepoId(id.to_string())),
                ..arm_report()
            };
            assert!(render(&report).contains("/sync-service · branch tako/"));
        }
    }

    #[test]
    fn the_time_prints_in_its_own_offset() {
        let report = ErrorReport {
            at: datetime!(2026-01-02 23:05 -9:30),
            ..arm_report()
        };
        assert!(render(&report).contains("on Fri 2 Jan 2026 at 23:05\n"));
    }

    #[test]
    fn the_log_keeps_its_last_40_lines() {
        let output: String = (1..=50).map(|line| format!("line {line}\n")).collect();
        let log = log_of(output);
        assert!(
            log.starts_with("last 40 lines):\n```text\nline 11\n"),
            "{log}"
        );
        assert!(log.ends_with("line 50\n```"), "{log}");
    }

    #[test]
    fn the_log_keeps_whole_lines_up_to_8_kb() {
        let line = "a".repeat(1023);
        let log = log_of([line.as_str(); 20].join("\n"));
        assert!(log.starts_with("last 8 lines):"), "{log}");
        assert_eq!(log.matches(&line).count(), 8);
    }

    #[test]
    fn a_line_over_8_kb_keeps_its_end() {
        let log = log_of(format!("{}end", "é".repeat(LOG_BYTES)));
        assert!(log.starts_with("last 1 line):"), "{log}");
        assert!(log.ends_with("end\n```"));
        assert!(log.len() < LOG_BYTES + 100);
    }

    #[test]
    fn a_log_with_a_code_fence_gets_a_longer_one() {
        let log = log_of("```\ncode\n```".to_string());
        assert_eq!(log, "last 3 lines):\n````text\n```\ncode\n```\n````");
    }
}
