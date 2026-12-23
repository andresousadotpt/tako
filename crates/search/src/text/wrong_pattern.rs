use std::error::Error;
use std::fmt;

use grep_regex::ErrorKind as BuildError;
use regex_syntax::ParserBuilder;
use regex_syntax::ast::{ErrorKind, Span};
use regex_syntax::hir;

const LINE_BREAK: &str = r"“\n” can't match, because tako looks at one line at a time";
const TOO_LARGE: &str = "it's too large. Make it shorter";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrongPattern {
    pub character: Option<usize>,
    pub why: String,
}

impl fmt::Display for WrongPattern {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "The pattern is wrong")?;
        if let Some(character) = self.character {
            write!(formatter, " at character {character}")?;
        }
        write!(formatter, ": {}.", self.why)
    }
}

impl Error for WrongPattern {}

impl From<&grep_regex::Error> for WrongPattern {
    fn from(error: &grep_regex::Error) -> WrongPattern {
        let why = match error.kind() {
            BuildError::NotAllowed(_) => LINE_BREAK.to_string(),
            BuildError::Regex(why) if why.contains("size limit") => TOO_LARGE.to_string(),
            _ => error.to_string(),
        };
        WrongPattern {
            character: None,
            why,
        }
    }
}

pub fn check(pattern: &str) -> Result<(), WrongPattern> {
    let mut parser = ParserBuilder::new().multi_line(true).utf8(false).build();
    let error = match parser.parse(pattern) {
        Ok(_) => return Ok(()),
        Err(error) => error,
    };
    let (span, why) = match &error {
        regex_syntax::Error::Parse(error) => (
            error.span(),
            why_not(error.kind(), &part(pattern, error.span())),
        ),
        regex_syntax::Error::Translate(error) => (
            error.span(),
            why_not_known(error.kind(), &part(pattern, error.span())),
        ),
        _ => {
            return Err(WrongPattern {
                character: None,
                why: error.to_string(),
            });
        }
    };
    let before = &pattern[..span.start.offset];
    Err(WrongPattern {
        character: Some(before.chars().count() + 1),
        why,
    })
}

fn part(pattern: &str, span: &Span) -> String {
    let part = &pattern[span.start.offset..span.end.offset];
    if part.is_empty() {
        pattern[span.start.offset..].chars().take(1).collect()
    } else {
        part.to_string()
    }
}

fn why_not(kind: &ErrorKind, part: &str) -> String {
    match kind {
        ErrorKind::GroupUnclosed => "“(” has no “)”".to_string(),
        ErrorKind::GroupUnopened => "“)” has no “(”".to_string(),
        ErrorKind::ClassUnclosed => "“[” has no “]”".to_string(),
        ErrorKind::RepetitionCountUnclosed => "“{” has no “}”".to_string(),
        ErrorKind::RepetitionMissing => format!("“{part}” has nothing to repeat"),
        ErrorKind::RepetitionCountInvalid | ErrorKind::ClassRangeInvalid => {
            format!("“{part}” starts higher than it ends")
        }
        ErrorKind::EscapeUnexpectedEof => format!("“{part}” has nothing after it"),
        ErrorKind::EscapeUnrecognized | ErrorKind::ClassEscapeInvalid => unknown(part),
        ErrorKind::UnsupportedBackreference | ErrorKind::UnsupportedLookAround => {
            format!("a pattern in tako can't use “{part}”")
        }
        _ => cant_read(part),
    }
}

fn why_not_known(kind: &hir::ErrorKind, part: &str) -> String {
    match kind {
        hir::ErrorKind::UnicodePropertyNotFound | hir::ErrorKind::UnicodePropertyValueNotFound => {
            unknown(part)
        }
        _ => cant_read(part),
    }
}

fn unknown(part: &str) -> String {
    format!("tako doesn't know “{part}”")
}

fn cant_read(part: &str) -> String {
    if part.is_empty() {
        "something is missing here".to_string()
    } else {
        format!("tako can't read “{part}”")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_says_what_is_wrong_and_where() {
        let cases = [
            ("withRetry(", "at character 10: “(” has no “)”."),
            ("é)", "at character 2: “)” has no “(”."),
            ("a[b", "at character 2: “[” has no “]”."),
            ("a{2", "at character 2: “{” has no “}”."),
            ("*a", "at character 1: “*” has nothing to repeat."),
            (
                "a{3,1}",
                "at character 2: “{3,1}” starts higher than it ends.",
            ),
            ("[z-a]", "at character 2: “z-a” starts higher than it ends."),
            (r"a\", r"at character 2: “\” has nothing after it."),
            (r"a\y", r"at character 2: tako doesn't know “\y”."),
            (
                r"(a)\1",
                r"at character 4: a pattern in tako can't use “\1”.",
            ),
            (
                "a(?=b)",
                "at character 2: a pattern in tako can't use “(?=”.",
            ),
            (r"\p{Old}", r"at character 1: tako doesn't know “\p{Old}”."),
            ("a{}", "at character 3: tako can't read “}”."),
            ("(?P<", "at character 5: something is missing here."),
        ];
        for (pattern, expected) in cases {
            let shown = check(pattern).unwrap_err().to_string();
            assert_eq!(
                shown,
                format!("The pattern is wrong {expected}"),
                "{pattern}"
            );
        }
    }

    #[test]
    fn a_good_pattern_has_no_error() {
        for pattern in ["", r"sleep\(.+\)", "a|b", r"\bfetch\w*", "^$"] {
            assert_eq!(check(pattern), Ok(()), "{pattern}");
        }
    }
}
