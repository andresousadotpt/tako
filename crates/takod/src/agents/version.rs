use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::run::run_within;

pub const VERSION_LIMIT: Duration = Duration::from_secs(2);

pub fn printed_by(
    program: &Path,
    args: &[String],
    path: &OsString,
    limit: Duration,
) -> Option<String> {
    let mut command = Command::new(program);
    command.args(args).env("PATH", path);
    let finished = run_within(&mut command, limit).ok()?;
    let printed = if finished.stdout.trim().is_empty() {
        finished.stderr
    } else {
        finished.stdout
    };
    printed
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

pub fn number_in(printed: &str) -> Option<String> {
    printed
        .split_whitespace()
        .map(|word| word.trim_start_matches('v'))
        .find(|word| numbers_of(word).is_some())
        .map(str::to_string)
}

pub fn is_older(version: &str, oldest: &str) -> bool {
    match (numbers_of(version), numbers_of(oldest)) {
        (Some(version), Some(oldest)) => version < oldest,
        _ => false,
    }
}

fn numbers_of(version: &str) -> Option<[u64; 3]> {
    let core = version.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|part| part.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_number_in_what_an_agent_prints() {
        for (printed, number) in [
            ("2.1.358 (Claude Code)", Some("2.1.358")),
            ("codex-cli 0.162.1", Some("0.162.1")),
            ("agent v1.2.3-beta.1", Some("1.2.3-beta.1")),
            ("no version here", None),
        ] {
            assert_eq!(number_in(printed).as_deref(), number, "{printed}");
        }
    }

    #[test]
    fn compares_versions_as_numbers() {
        assert!(is_older("0.99.0", "0.162.1"));
        assert!(!is_older("0.162.1", "0.162.1"));
        assert!(!is_older("2.0.0", "1.9.9"));
        assert!(!is_older("unknown", "1.0.0"));
    }
}
