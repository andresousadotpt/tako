mod allowlist;
mod detector;
mod entropy;
mod pattern;
mod rule;
mod rule_file;
mod spans;

use std::ops::Range;
use std::sync::LazyLock;

use detector::Detector;

pub const REDACTED: &str = "[REDACTED]";

static GITLEAKS: LazyLock<Detector> = LazyLock::new(Detector::from_gitleaks_rules);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redacted {
    pub text: String,
    pub removed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretLine<'t> {
    pub index: usize,
    pub exact: &'t str,
    pub shown: String,
}

pub fn redact(text: &str, known_values: &[impl AsRef<str>]) -> String {
    redact_counted(text, known_values).text
}

pub fn redact_last_lines(text: &str, count: usize, known_values: &[impl AsRef<str>]) -> String {
    let redacted = redact(text, known_values);
    let lines: Vec<&str> = redacted.trim_end().lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

pub fn redact_counted(text: &str, known_values: &[impl AsRef<str>]) -> Redacted {
    let merged = secret_ranges(text, known_values);
    Redacted {
        text: spans::replace(text, &merged, REDACTED),
        removed: merged.len(),
    }
}

pub fn secret_lines<'t>(text: &'t str, known_values: &[impl AsRef<str>]) -> Vec<SecretLine<'t>> {
    let secrets = secret_ranges(text, known_values);
    let mut start = 0;
    let mut found = Vec::new();
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let whole = start..start + line.len();
        start = whole.end;
        let begin_here: Vec<Range<usize>> = secrets
            .iter()
            .filter(|secret| whole.contains(&secret.start))
            .cloned()
            .collect();
        let Some(last) = begin_here.last() else {
            continue;
        };
        found.push(SecretLine {
            index,
            exact: &text[whole.start..whole.end.max(last.end)],
            shown: shown_line(text, whole, &secrets),
        });
    }
    found
}

pub fn redact_line(text: &str, index: usize, known_values: &[impl AsRef<str>]) -> Option<String> {
    let mut lines = text.split_inclusive('\n');
    let start: usize = lines.by_ref().take(index).map(str::len).sum();
    let line = start..start + lines.next()?.len();
    Some(shown_line(text, line, &secret_ranges(text, known_values)))
}

fn shown_line(text: &str, line: Range<usize>, secrets: &[Range<usize>]) -> String {
    let in_the_line: Vec<Range<usize>> = secrets
        .iter()
        .map(|secret| secret.start.max(line.start)..secret.end.min(line.end))
        .filter(|part| part.start < part.end)
        .map(|part| part.start - line.start..part.end - line.start)
        .collect();
    let shown = spans::replace(&text[line], &in_the_line, REDACTED);
    shown.trim_end().to_string()
}

fn secret_ranges(text: &str, known_values: &[impl AsRef<str>]) -> Vec<Range<usize>> {
    let mut found = GITLEAKS.find(text);
    found.extend(known_value_ranges(text, known_values));
    spans::merge(text, found)
}

fn known_value_ranges(text: &str, known_values: &[impl AsRef<str>]) -> Vec<Range<usize>> {
    known_values
        .iter()
        .map(AsRef::as_ref)
        .filter(|value| !value.is_empty())
        .flat_map(|value| {
            text.match_indices(value)
                .map(|(start, found)| start..start + found.len())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_VALUES: [&str; 0] = [];

    #[test]
    fn a_line_in_the_middle_of_a_secret_shows_nothing_of_it() {
        let text = "before\nfirst half\nsecond half\nafter\n";
        let known = ["first half\nsecond half"];
        let shown = |index| redact_line(text, index, &known);
        assert_eq!(shown(0).as_deref(), Some("before"));
        assert_eq!(shown(1).as_deref(), Some(REDACTED));
        assert_eq!(shown(2).as_deref(), Some(REDACTED));
        assert_eq!(shown(3).as_deref(), Some("after"));
        assert_eq!(shown(4), None);
    }

    #[test]
    fn replaces_every_known_value() {
        let text = "first one, then two, then one again";
        assert_eq!(
            redact(text, &["one", "two"]),
            "first [REDACTED], then [REDACTED], then [REDACTED] again"
        );
    }

    #[test]
    fn skips_an_empty_known_value() {
        assert_eq!(redact("plain text", &[""]), "plain text");
    }

    #[test]
    fn redacts_before_it_keeps_the_last_lines() {
        let text = "start\nfirst half\nsecond half\nend\n";
        assert_eq!(
            redact_last_lines(text, 2, &["first half\nsecond half"]),
            "[REDACTED]\nend"
        );
        assert_eq!(redact_last_lines("one\ntwo\n", 5, &NO_VALUES), "one\ntwo");
    }

    fn lines<'t>(text: &'t str, known: &[&str]) -> Vec<(usize, &'t str, String)> {
        secret_lines(text, known)
            .into_iter()
            .map(|line| (line.index, line.exact, line.shown))
            .collect()
    }

    #[test]
    fn finds_each_line_where_a_secret_begins() {
        let text = "a = 1\nb = 'blue-door' or 'red-door'\nc = 'blue-door'";
        assert_eq!(
            lines(text, &["blue-door", "red-door"]),
            [
                (
                    1,
                    "b = 'blue-door' or 'red-door'\n",
                    "b = '[REDACTED]' or '[REDACTED]'".to_string()
                ),
                (2, "c = 'blue-door'", "c = '[REDACTED]'".to_string()),
            ]
        );
        assert!(lines(text, &[]).is_empty());
    }

    #[test]
    fn a_secret_over_several_lines_shows_its_first_one() {
        let text = "key = first half\nsecond half;\nend\n";
        assert_eq!(
            lines(text, &["first half\nsecond half"]),
            [(
                0,
                "key = first half\nsecond half",
                "key = [REDACTED]".to_string()
            )]
        );
    }

    #[test]
    fn leaves_text_with_no_keyword_as_it_is() {
        let text = "Nothing to see here.";
        assert_eq!(redact(text, &NO_VALUES), text);
    }
}
