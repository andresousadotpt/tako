use serde::{Deserialize, Serialize};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub path: String,
    pub old: String,
    pub new: String,
}

impl FixedError {
    pub fn of(output: &str, edits: &[Edit], passed_with: String) -> Option<FixedError> {
        let error = last_lines(output);
        if edits.is_empty() || teaches_nothing(&error) {
            return None;
        }
        Some(FixedError {
            error,
            fix: in_words(edits),
            passed_with,
        })
    }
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
    use super::*;

    fn found(output: &str, edits: &[Edit]) -> Option<FixedError> {
        FixedError::of(output, edits, "npm test".to_string())
    }

    fn awaits() -> Edit {
        Edit {
            path: "src/client.ts".to_string(),
            old: "send()".to_string(),
            new: "await send()".to_string(),
        }
    }

    #[test]
    fn an_error_and_the_lines_that_changed_make_it() {
        let colored = "\u{1b}[31mexpected 200, got Promise\u{1b}[0m";
        let fixed = found(colored, &[awaits()]).unwrap();
        assert_eq!(fixed.error, "expected 200, got Promise");
        assert_eq!(fixed.fix, "client.ts\n-send()\n+await send()");
        assert_eq!(fixed.passed_with, "npm test");
        assert_eq!(found(colored, &[]), None);
    }

    #[test]
    fn a_typo_or_a_missing_import_teaches_nothing() {
        for error in [
            "error[E0432]: unresolved import `serde`",
            "NameError: name 'retires' is not defined",
            "SyntaxError: Unexpected token",
            "zsh: command not found: pnpm",
        ] {
            assert_eq!(found(error, &[awaits()]), None, "{error}");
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
