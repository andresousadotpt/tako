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

pub fn redact(text: &str, known_values: &[impl AsRef<str>]) -> String {
    redact_counted(text, known_values).text
}

pub fn redact_last_lines(text: &str, count: usize, known_values: &[impl AsRef<str>]) -> String {
    let redacted = redact(text, known_values);
    let lines: Vec<&str> = redacted.trim_end().lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

pub fn redact_counted(text: &str, known_values: &[impl AsRef<str>]) -> Redacted {
    let mut found = GITLEAKS.find(text);
    found.extend(known_value_ranges(text, known_values));
    let merged = spans::merge(text, found);
    Redacted {
        text: spans::replace(text, &merged, REDACTED),
        removed: merged.len(),
    }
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

    #[test]
    fn leaves_text_with_no_keyword_as_it_is() {
        let text = "Nothing to see here.";
        assert_eq!(redact(text, &NO_VALUES), text);
    }
}
