use tako_protocol::language_server::{SpanEdit, TextPlace};

use crate::language_servers::documents::{Lines, line_of};

const RAW: &str = "r#";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldName(pub String);

impl OldName {
    pub fn is_replaced_by(&self, edits: &[SpanEdit], text: &str) -> bool {
        let lines = Lines::of(text);
        edits.iter().all(|edit| {
            if edit.span.start == edit.span.end {
                return self.is_next_to(edit.span.start, text);
            }
            let replaced = lines.on_one_line(edit.span);
            replaced.is_some_and(|replaced| self.is_the_name(replaced))
        })
    }

    fn is_the_name(&self, word: &str) -> bool {
        let plain = |name: &str| name.strip_prefix(RAW).unwrap_or(name).to_string();
        plain(word) == plain(&self.0)
    }

    fn is_next_to(&self, place: TextPlace, text: &str) -> bool {
        let around = line_of(text, place.line).split_at_checked(place.column as usize);
        around
            .is_some_and(|(before, after)| before.ends_with(&self.0) || after.starts_with(&self.0))
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::language_server::TextSpan;

    use super::*;

    const TEXT: &str = "let p = P { base };\nr#base(\"🐙\", base)\nother\n";

    fn is_right(line: u32, start: u32, end: u32) -> bool {
        let place = |column| TextPlace { line, column };
        let span = TextSpan {
            start: place(start),
            end: place(end),
        };
        let edit = SpanEdit {
            span,
            text: "bottom".to_string(),
        };
        OldName("base".to_string()).is_replaced_by(&[edit], TEXT)
    }

    #[test]
    fn only_the_old_name_can_be_replaced() {
        assert!(is_right(0, 12, 16));
        assert!(is_right(1, 0, 6));
        assert!(is_right(1, 15, 19));
        assert!(!is_right(0, 12, 15));
        assert!(!is_right(2, 0, 5));
        assert!(!is_right(9, 0, 4));
    }

    #[test]
    fn a_text_can_only_be_added_next_to_the_old_name() {
        assert!(is_right(0, 16, 16));
        assert!(is_right(0, 12, 12));
        assert!(!is_right(0, 4, 4));
        assert!(!is_right(2, 0, 0));
    }
}
