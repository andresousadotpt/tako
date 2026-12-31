use std::fmt;

use serde::{Deserialize, Serialize};

const BYTE_ORDER_MARK: char = '\u{feff}';
const MARKER: &str = "---";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frontmatter<'a> {
    pub yaml: Option<&'a str>,
    pub body: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnclosedFrontmatter;

impl fmt::Display for UnclosedFrontmatter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("The frontmatter starts with --- but has no closing --- line.")
    }
}

impl std::error::Error for UnclosedFrontmatter {}

pub fn split_frontmatter(text: &str) -> Result<Frontmatter<'_>, UnclosedFrontmatter> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let Some(after_opening) = after_marker_line(text) else {
        return Ok(Frontmatter {
            yaml: None,
            body: text,
        });
    };
    let mut yaml_length = 0;
    for line in after_opening.split_inclusive('\n') {
        if is_marker(line) {
            return Ok(Frontmatter {
                yaml: Some(&after_opening[..yaml_length]),
                body: &after_opening[yaml_length + line.len()..],
            });
        }
        yaml_length += line.len();
    }
    Err(UnclosedFrontmatter)
}

fn after_marker_line(text: &str) -> Option<&str> {
    let first_line = text.split_inclusive('\n').next()?;
    is_marker(first_line).then(|| &text[first_line.len()..])
}

fn is_marker(line: &str) -> bool {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    line == MARKER
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WrittenBy {
    #[default]
    You,
    Tako,
    Bot,
}

impl WrittenBy {
    pub fn as_str(self) -> &'static str {
        match self {
            WrittenBy::You => "you",
            WrittenBy::Tako => "tako",
            WrittenBy::Bot => "bot",
        }
    }

    pub fn from_name(name: &str) -> Option<WrittenBy> {
        [WrittenBy::You, WrittenBy::Tako, WrittenBy::Bot]
            .into_iter()
            .find(|by| by.as_str() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str) -> Frontmatter<'_> {
        split_frontmatter(text).unwrap()
    }

    #[test]
    fn a_file_with_no_marker_has_no_frontmatter() {
        let text = "# Notes\n---\nmore\n";
        assert_eq!(
            split(text),
            Frontmatter {
                yaml: None,
                body: text
            }
        );
    }

    #[test]
    fn splits_on_the_two_marker_lines() {
        let text = "---\ntitle: Retry\n---\n# Body\n";
        assert_eq!(
            split(text),
            Frontmatter {
                yaml: Some("title: Retry\n"),
                body: "# Body\n"
            }
        );
    }

    #[test]
    fn one_marker_is_an_error() {
        assert_eq!(
            split_frontmatter("---\ntitle: Retry\n"),
            Err(UnclosedFrontmatter)
        );
        assert_eq!(split_frontmatter("---"), Err(UnclosedFrontmatter));
    }

    #[test]
    fn takes_crlf_line_ends() {
        let text = "---\r\ntitle: Retry\r\n---\r\nBody\r\n";
        assert_eq!(
            split(text),
            Frontmatter {
                yaml: Some("title: Retry\r\n"),
                body: "Body\r\n"
            }
        );
    }

    #[test]
    fn drops_a_byte_order_mark() {
        let text = "\u{feff}---\ntitle: Retry\n---\nBody\n";
        assert_eq!(split(text).yaml, Some("title: Retry\n"));
    }

    #[test]
    fn a_marker_inside_the_body_stays_in_the_body() {
        let text = "---\ntitle: Retry\n---\nabove\n---\nbelow\n";
        assert_eq!(split(text).body, "above\n---\nbelow\n");
    }

    #[test]
    fn a_marker_with_more_text_is_not_a_marker() {
        let text = "--- \ntitle: Retry\n";
        assert_eq!(split(text).yaml, None);
    }

    #[test]
    fn empty_frontmatter_is_empty_yaml() {
        assert_eq!(split("---\n---\nBody\n").yaml, Some(""));
    }

    #[test]
    fn who_wrote_it_reads_back_from_its_name() {
        for by in [WrittenBy::You, WrittenBy::Tako, WrittenBy::Bot] {
            assert_eq!(WrittenBy::from_name(by.as_str()), Some(by));
            assert_eq!(serde_json::to_value(by).unwrap(), by.as_str());
        }
        assert_eq!(WrittenBy::from_name("me"), None);
    }
}
