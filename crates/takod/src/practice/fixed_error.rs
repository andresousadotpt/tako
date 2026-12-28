use serde::{Deserialize, Serialize};

use super::calls::{Call, Calls, Edit};
use crate::agents::requests::Requests;

const LAST_LINES: usize = 40;
const MOST_LINES_OF_A_FIX: usize = 40;
const LONGEST_LINE: usize = 300;
const ESCAPE: char = '\u{1b}';
const TEACHES_NOTHING: [&str; 36] = [
    "cannot find module",
    "can't resolve",
    "module not found",
    "no module named",
    "unresolved import",
    "unresolved module",
    "cannot find package",
    "is not in std",
    "cannot find name",
    "cannot find value",
    "cannot find function",
    "cannot find type",
    "cannot find macro",
    "nameerror",
    "is not defined",
    "undefined:",
    "undefined name",
    "undeclared",
    "syntaxerror",
    "syntax error",
    "indentationerror",
    "unexpected token",
    "parsing error",
    "expected one of",
    "would reformat",
    "code style issues found",
    "diff in ",
    "command not found",
    "no such file or directory",
    "executable file not found",
    "enotfound",
    "etimedout",
    "econnreset",
    "could not resolve host",
    "network is unreachable",
    "temporary failure in name resolution",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixedError {
    pub error: String,
    pub fix: String,
    pub passed_with: String,
}

pub fn newest_in(calls: &Calls, requests: Option<&Requests>) -> Option<FixedError> {
    let calls = calls.all();
    let mut newest_first = calls.iter().enumerate().rev();
    newest_first.find_map(|(at, passed)| {
        let command = passed.command(requests).filter(|_| !passed.has_failed())?;
        let earlier = &calls[..at];
        let runs = |call: &Call| call.command(requests).as_ref() == Some(&command);
        let failed_at = earlier.iter().rposition(runs)?;
        let failed = Some(&earlier[failed_at]).filter(|call| call.has_an_error())?;
        let between = earlier[failed_at + 1..].iter();
        let edits: Vec<Edit> = between.flat_map(Call::edits).collect();
        let error = last_lines(&failed.output());
        if edits.is_empty() || teaches_nothing(&error) {
            return None;
        }
        Some(FixedError {
            error,
            fix: in_words(&edits),
            passed_with: command,
        })
    })
}

fn teaches_nothing(error: &str) -> bool {
    let error = error.to_lowercase();
    TEACHES_NOTHING.iter().any(|words| error.contains(words))
}

fn last_lines(output: &str) -> String {
    let text = without_colors(output);
    let lines: Vec<&str> = text.trim_end().lines().collect();
    let first = lines.len().saturating_sub(LAST_LINES);
    let lines: Vec<String> = lines[first..].iter().map(|line| cut(line)).collect();
    lines.join("\n")
}

fn without_colors(text: &str) -> String {
    let mut kept = String::new();
    let mut parts = text.split(ESCAPE);
    kept.extend(parts.next());
    for part in parts {
        let is_color = |code: &str| code.chars().all(|own| own.is_ascii_digit() || own == ';');
        let rest = part.strip_prefix('[').and_then(|own| own.split_once('m'));
        kept.push_str(match rest {
            Some((code, rest)) if is_color(code) => rest,
            _ => part,
        });
    }
    kept
}

fn cut(line: &str) -> String {
    line.trim_end().chars().take(LONGEST_LINE).collect()
}

fn in_words(edits: &[Edit]) -> String {
    let marked = |mark: char, text: &str| -> Vec<String> {
        text.lines()
            .map(|line| format!("{mark}{}", cut(line)))
            .collect()
    };
    let mut lines = Vec::new();
    for Edit { path, old, new } in edits {
        let name = path.rsplit('/').next().unwrap_or(path);
        lines.push(name.to_string());
        lines.extend(marked('-', old));
        lines.extend(marked('+', new));
    }
    lines.truncate(MOST_LINES_OF_A_FIX);
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::calls::{
        calls_in,
        samples::{edited, ran, requests},
    };
    use super::*;

    const NEVER_AWAITED: &str = "\u{1b}[31mexpected 200, got Promise\u{1b}[0m";

    fn test_run(id: &str, status: &str, output: &str) -> Vec<Value> {
        ran(id, json!("npm test"), status, output).to_vec()
    }

    fn edit(id: &str) -> Vec<Value> {
        vec![edited(id, "/work/src/client.ts", "send()", "await send()")]
    }

    fn found(history: &[Vec<Value>]) -> Option<FixedError> {
        newest_in(&calls_in(&history.concat()), Some(&requests()))
    }

    #[test]
    fn an_error_counts_when_the_same_command_passes_after_an_edit() {
        let fails = test_run("1", "failed", NEVER_AWAITED);
        let passes = test_run("3", "completed", "ok");
        let fixed = found(&[fails.clone(), edit("2"), passes.clone()]).unwrap();
        assert_eq!(fixed.error, "expected 200, got Promise");
        assert_eq!(fixed.fix, "client.ts\n-send()\n+await send()");
        assert_eq!(fixed.passed_with, "npm test");
        assert_eq!(found(&[fails.clone(), passes]), None);
        let still_fails = test_run("3", "failed", NEVER_AWAITED);
        assert_eq!(found(&[fails, edit("2"), still_fails]), None);
    }

    #[test]
    fn a_typo_or_a_missing_import_teaches_nothing() {
        for error in [
            "error[E0432]: unresolved import `serde`",
            "NameError: name 'retires' is not defined",
            "SyntaxError: Unexpected token",
            "zsh: command not found: pnpm",
        ] {
            let fails = test_run("1", "failed", error);
            let passes = test_run("3", "completed", "ok");
            assert_eq!(found(&[fails, edit("2"), passes]), None, "{error}");
        }
    }

    #[test]
    fn only_the_end_of_a_long_error_stays() {
        let long: Vec<String> = (0..100).map(|line| format!("line {line}")).collect();
        let lines = last_lines(&long.join("\n"));
        assert_eq!(lines.lines().count(), LAST_LINES);
        assert!(lines.ends_with("line 99"));
    }
}
