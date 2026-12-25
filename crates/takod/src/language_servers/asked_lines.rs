use lsp_types::Range;
use tako_protocol::language_server::{LineRange, MAX_ASKED_LINES, TextPlace};

use super::documents::to_position;

pub fn at_most(asked: LineRange) -> LineRange {
    let last_allowed = asked.first.saturating_add(MAX_ASKED_LINES - 1);
    LineRange {
        last: asked.last.min(last_allowed),
        ..asked
    }
}

pub fn range_of(lines: LineRange, text: &str) -> Range {
    let last_of_the_text = text.split('\n').count() as u32 - 1;
    let place = |line: u32, column| {
        let line = line.min(last_of_the_text);
        to_position(text, TextPlace { line, column })
    };
    Range::new(place(lines.first, 0), place(lines.last, u32::MAX))
}

#[cfg(test)]
mod tests {
    use lsp_types::Position;

    use super::*;

    const TEXT: &str = "let 🐙 = retry(3);\nlet b = 1;\nlet c = 2;\n";
    const FEW: LineRange = LineRange { first: 0, last: 3 };

    #[test]
    fn the_asked_lines_have_a_limit_and_stay_in_the_text() {
        let asked = at_most(LineRange {
            first: 7,
            last: u32::MAX,
        });
        assert_eq!(asked.last, 7 + MAX_ASKED_LINES - 1);
        assert_eq!(at_most(FEW), FEW);
        let range = range_of(LineRange { first: 0, last: 0 }, TEXT);
        assert_eq!(range, Range::new(Position::new(0, 0), Position::new(0, 18)));
        let past_the_end = LineRange { first: 2, last: 90 };
        let to_the_end = Range::new(Position::new(2, 0), Position::new(3, 0));
        assert_eq!(range_of(past_the_end, TEXT), to_the_end);
    }
}
