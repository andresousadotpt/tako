use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

const HASH_CONTEXT: &str = "tako practice item lines v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLines {
    #[serde(rename = "code")]
    pub path: String,
    pub lines: Lines,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub before_the_fix: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Lines {
    pub from: usize,
    pub to: usize,
}

impl SourceLines {
    pub fn new(path: &str, lines: Lines, text: &str) -> SourceLines {
        SourceLines {
            path: path.to_string(),
            lines,
            hash: hash_of(text),
            commit: None,
            before_the_fix: false,
        }
    }

    pub fn before_the_fix(self, commit: &str) -> SourceLines {
        SourceLines {
            commit: Some(commit.to_string()),
            before_the_fix: true,
            ..self
        }
    }

    pub fn overlaps(&self, other: &SourceLines) -> bool {
        let starts_before_the_end = |one: Lines, two: Lines| one.from <= two.to;
        self.path == other.path
            && starts_before_the_end(self.lines, other.lines)
            && starts_before_the_end(other.lines, self.lines)
    }
}

impl SourceLines {
    pub fn find_in(&self, text: &str) -> Option<Lines> {
        let lines: Vec<&str> = text.lines().collect();
        let count = self.lines.count();
        let is_here = |first: &usize| hash_of_lines(&lines[*first..first + count]) == self.hash;
        let firsts = 0..(lines.len() + 1).saturating_sub(count);
        let old_first = self.lines.from - 1;
        let nearest = firsts
            .filter(is_here)
            .min_by_key(|first| first.abs_diff(old_first))?;
        Some(Lines {
            from: nearest + 1,
            to: nearest + count,
        })
    }
}

impl Lines {
    fn count(self) -> usize {
        self.to - self.from + 1
    }

    pub fn in_text(self, text: &str) -> Option<String> {
        let count = self.count();
        let skipped = self.from.checked_sub(1)?;
        let lines: Vec<&str> = text.lines().skip(skipped).take(count).collect();
        (lines.len() == count).then(|| lines.join("\n"))
    }
}

pub fn hash_of(text: &str) -> String {
    hash_of_lines(&text.lines().collect::<Vec<&str>>())
}

fn hash_of_lines(lines: &[&str]) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(HASH_CONTEXT);
    for line in lines {
        hasher.update(line.trim().as_bytes());
        hasher.update(b"\n");
    }
    hasher.finalize().to_hex()[..16].to_string()
}

impl fmt::Display for Lines {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}-{}", self.from, self.to)
    }
}

impl FromStr for Lines {
    type Err = String;

    fn from_str(text: &str) -> Result<Lines, String> {
        let wrong = || format!("{text} isn't a range of lines, like 41-45.");
        let (from, to) = text.split_once('-').ok_or_else(wrong)?;
        let number = |text: &str| text.trim().parse::<usize>().map_err(|_| wrong());
        let (from, to) = (number(from)?, number(to)?);
        if from == 0 || to < from {
            return Err(wrong());
        }
        Ok(Lines { from, to })
    }
}

impl TryFrom<String> for Lines {
    type Error = String;

    fn try_from(text: String) -> Result<Lines, String> {
        text.parse()
    }
}

impl From<Lines> for String {
    fn from(lines: Lines) -> String {
        lines.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Lines {
        text.parse().unwrap()
    }

    #[test]
    fn a_range_holds_whole_lines_that_exist() {
        let text = "one\ntwo\nthree\n";
        assert_eq!(lines("2-3").in_text(text).as_deref(), Some("two\nthree"));
        assert_eq!(lines("3-4").in_text(text), None);
        for wrong in ["0-1", "3-2", "3", "a-b"] {
            assert!(wrong.parse::<Lines>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_hash_doesnt_see_indentation() {
        assert_eq!(
            hash_of("if (a) {\n  b()\n}"),
            hash_of("  if (a) {\n\tb()\n  }")
        );
        assert_ne!(hash_of("b()"), hash_of("c()"));
    }

    #[test]
    fn the_nearest_same_lines_are_found_again() {
        let source = SourceLines::new("a.ts", lines("3-4"), "send()\nsave()");
        let found = |text: &str| source.find_in(text);
        let twice = "send()\nsave()\n\n  send()\n  save()\n";
        assert_eq!(found(twice), Some(lines("4-5")));
        assert_eq!(found("send()\nsave()"), Some(lines("1-2")));
        assert_eq!(found("send()\n\nsave()"), None);
        assert_eq!(found("send()"), None);
        assert_eq!(found(""), None);
    }

    #[test]
    fn two_places_overlap_only_in_the_same_file() {
        let at = |path: &str, range: &str| SourceLines::new(path, lines(range), "");
        assert!(at("a.ts", "1-5").overlaps(&at("a.ts", "5-9")));
        assert!(!at("a.ts", "1-5").overlaps(&at("a.ts", "6-9")));
        assert!(!at("a.ts", "1-5").overlaps(&at("b.ts", "1-5")));
    }
}
