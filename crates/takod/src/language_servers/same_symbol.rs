use lsp_types::DocumentHighlight;
use tako_protocol::language_server::{MAX_SAME_SYMBOL, TextPlace, TextSpan};

use super::documents::Lines;

pub fn same_symbol(answer: Vec<DocumentHighlight>, at: TextPlace, text: &str) -> Vec<TextSpan> {
    let lines = Lines::of(text);
    let mut spans: Vec<TextSpan> = answer
        .into_iter()
        .filter_map(|found| {
            Some(TextSpan {
                start: lines.place(found.range.start)?,
                end: lines.place(found.range.end)?,
            })
        })
        .collect();
    let name = spans
        .iter()
        .find(|span| span.contains(at))
        .and_then(|span| lines.on_one_line(*span))
        .filter(|name| !name.is_empty());
    let Some(name) = name else {
        return Vec::new();
    };
    spans.retain(|span| lines.on_one_line(*span) == Some(name));
    spans.sort_by_key(|span| span.start);
    spans.dedup();
    nearest(spans, at)
}

fn nearest(mut spans: Vec<TextSpan>, at: TextPlace) -> Vec<TextSpan> {
    if spans.len() > MAX_SAME_SYMBOL {
        spans.sort_by_key(|span| span.start.line.abs_diff(at.line));
        spans.truncate(MAX_SAME_SYMBOL);
        spans.sort_by_key(|span| span.start);
    }
    spans
}

#[cfg(test)]
mod tests {
    use lsp_types::{Position, Range};

    use super::*;

    const TEXT: &str = "🐙 batch of batch\nreturn batch\nbat ch\n";

    fn found(line: u32, start: u32, end: u32) -> DocumentHighlight {
        DocumentHighlight {
            range: Range::new(Position::new(line, start), Position::new(line, end)),
            kind: None,
        }
    }

    fn at(line: u32, column: u32) -> TextPlace {
        TextPlace { line, column }
    }

    fn starts(spans: &[TextSpan]) -> Vec<(u32, u32)> {
        let starts = spans.iter().map(|span| span.start);
        starts.map(|start| (start.line, start.column)).collect()
    }

    #[test]
    fn the_uses_come_in_order_and_count_in_bytes() {
        let answer = vec![
            found(1, 7, 12),
            found(0, 12, 17),
            found(0, 3, 8),
            found(0, 3, 8),
        ];
        for caret in [at(0, 5), at(0, 7), at(0, 10)] {
            let spans = same_symbol(answer.clone(), caret, TEXT);
            assert_eq!(starts(&spans), [(0, 5), (0, 14), (1, 7)], "{caret:?}");
        }
    }

    #[test]
    fn a_span_with_another_text_or_outside_the_file_is_left_out() {
        let over_two_lines = DocumentHighlight {
            range: Range::new(Position::new(0, 3), Position::new(1, 2)),
            kind: None,
        };
        let answer = vec![
            found(0, 3, 8),
            found(1, 0, 6),
            found(2, 0, 6),
            found(9, 0, 5),
            found(1, 12, 7),
            over_two_lines,
        ];
        assert_eq!(starts(&same_symbol(answer, at(0, 5), TEXT)), [(0, 5)]);
    }

    #[test]
    fn nothing_is_the_same_symbol_when_the_answer_isnt_about_your_caret() {
        assert_eq!(same_symbol(vec![found(1, 7, 12)], at(0, 5), TEXT), []);
        assert_eq!(same_symbol(vec![found(0, 3, 3)], at(0, 5), TEXT), []);
        assert_eq!(same_symbol(Vec::new(), at(0, 5), TEXT), []);
    }

    #[test]
    fn with_too_many_uses_the_nearest_ones_stay() {
        let lines = u32::try_from(MAX_SAME_SYMBOL * 3).unwrap();
        let answer = (0..lines).map(|line| found(line, 0, 1)).collect();
        let caret = lines / 2;
        let spans = same_symbol(answer, at(caret, 0), &"a\n".repeat(lines as usize));
        assert_eq!(spans.len(), MAX_SAME_SYMBOL);
        let half = u32::try_from(MAX_SAME_SYMBOL / 2).unwrap();
        assert_eq!(spans[0].start.line, caret - half);
        assert!(spans.is_sorted_by_key(|span| span.start));
    }
}
