use std::sync::Arc;

use lsp_types::request::InlayHintRequest;
use lsp_types::{
    InlayHint, InlayHintKind, InlayHintLabel, InlayHintParams, Range, TextDocumentIdentifier,
};
use tako_protocol::RpcError;
use tako_protocol::language_server::{
    Hint, HintKind, LineRange, MAX_HINT_LINES, MAX_HINTS, TextPlace,
};

use super::documents::{Lines, to_position};
use super::running::{Answer, Ask, Gone, Request, blocking, or_error};
use super::symbols::on_one_line;

const LONGEST_HINT: usize = 100;
const CUT: &str = "…";

fn at_most(asked: LineRange) -> LineRange {
    let last_allowed = asked.first.saturating_add(MAX_HINT_LINES - 1);
    LineRange {
        last: asked.last.min(last_allowed),
        ..asked
    }
}

fn range_of(lines: LineRange, text: &str) -> Range {
    let place = |line, column| to_position(text, TextPlace { line, column });
    Range::new(place(lines.first, 0), place(lines.last, u32::MAX))
}

fn hints(found: Vec<InlayHint>, asked: LineRange, text: &str) -> Vec<Hint> {
    let lines = Lines::of(text);
    let mut hints: Vec<Hint> = found
        .into_iter()
        .filter(|hint| asked.contains(hint.position.line))
        .filter_map(|hint| {
            Some(Hint {
                at: lines.place(hint.position)?,
                text: shown_text(&hint)?,
                kind: kind_of(&hint)?,
            })
        })
        .collect();
    hints.sort_by_key(|hint| hint.at);
    hints.truncate(MAX_HINTS);
    hints
}

fn kind_of(hint: &InlayHint) -> Option<HintKind> {
    match hint.kind {
        Some(InlayHintKind::TYPE) => Some(HintKind::Type),
        Some(InlayHintKind::PARAMETER) => Some(HintKind::ParameterName),
        _ => None,
    }
}

fn shown_text(hint: &InlayHint) -> Option<String> {
    let label = match &hint.label {
        InlayHintLabel::String(label) => label.clone(),
        InlayHintLabel::LabelParts(parts) => parts.iter().map(|part| part.value.as_str()).collect(),
    };
    let mut text = on_one_line(&label, LONGEST_HINT + 1);
    if text.is_empty() {
        return None;
    }
    if text.chars().count() > LONGEST_HINT {
        text.pop();
        text.push_str(CUT);
    }
    let is_after_a_name = text.starts_with(':');
    let before = if hint.padding_left == Some(true) && !is_after_a_name {
        " "
    } else {
        ""
    };
    let after = if hint.padding_right == Some(true) {
        " "
    } else {
        ""
    };
    Some(format!("{before}{text}{after}"))
}

impl Request {
    pub(super) async fn hints(
        self,
        lines: LineRange,
        ask: &Ask,
        text_document: TextDocumentIdentifier,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let asked = at_most(lines);
        let params = InlayHintParams {
            work_done_progress_params: Default::default(),
            text_document,
            range: range_of(asked, &ask.document.text),
        };
        let found = match or_error(self.client.request::<InlayHintRequest>(params).await)? {
            Ok(found) => found.unwrap_or_default(),
            Err(error) => return Ok(Err(error)),
        };
        let text = Arc::clone(&ask.document.text);
        Ok(blocking(move || Answer::Hints(hints(found, asked, &text))).await)
    }
}

#[cfg(test)]
mod tests {
    use lsp_types::{InlayHintLabelPart, Position};

    use super::*;

    const TEXT: &str = "let 🐙 = retry(3);\nlet b = 1;\nlet c = 2;\n";
    const EVERY_LINE: LineRange = LineRange { first: 0, last: 3 };

    fn found(line: u32, character: u32, label: &str) -> InlayHint {
        InlayHint {
            position: Position::new(line, character),
            label: InlayHintLabel::String(label.to_string()),
            kind: Some(InlayHintKind::TYPE),
            text_edits: None,
            tooltip: None,
            padding_left: None,
            padding_right: None,
            data: None,
        }
    }

    fn texts(found: Vec<InlayHint>) -> Vec<String> {
        let hints = hints(found, EVERY_LINE, TEXT).into_iter();
        hints.map(|hint| hint.text).collect()
    }

    #[test]
    fn hints_come_in_order_and_count_in_bytes() {
        let parts = ["times", ":"].map(|part| InlayHintLabelPart {
            value: part.to_string(),
            ..Default::default()
        });
        let parameter = InlayHint {
            label: InlayHintLabel::LabelParts(parts.to_vec()),
            kind: Some(InlayHintKind::PARAMETER),
            padding_right: Some(true),
            ..found(0, 15, "")
        };
        let hint = |line, column, text: &str, kind| Hint {
            at: TextPlace { line, column },
            text: text.to_string(),
            kind,
        };
        assert_eq!(
            hints(
                vec![found(1, 5, ": u8"), parameter, found(0, 6, ": u16")],
                EVERY_LINE,
                TEXT
            ),
            [
                hint(0, 8, ": u16", HintKind::Type),
                hint(0, 17, "times: ", HintKind::ParameterName),
                hint(1, 5, ": u8", HintKind::Type),
            ]
        );
    }

    #[test]
    fn only_the_asked_lines_have_hints() {
        let answer = vec![found(0, 6, ": a"), found(1, 5, ": b"), found(2, 5, ": c")];
        let second = LineRange { first: 1, last: 1 };
        let hints = hints(answer, second, TEXT);
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0].text, ": b");
        assert_eq!(texts(vec![found(3, 0, ": d"), found(9, 0, ": e")]), [": d"]);
    }

    #[test]
    fn a_hint_with_no_kind_or_no_text_is_left_out() {
        let end_of_a_block = InlayHint {
            kind: None,
            ..found(0, 6, "fn main")
        };
        assert!(texts(vec![end_of_a_block, found(0, 6, " \n ")]).is_empty());
    }

    #[test]
    fn a_hint_is_one_short_line() {
        let long = "x".repeat(100);
        assert_eq!(texts(vec![found(0, 6, &long)]), std::slice::from_ref(&long));
        let cut = format!("{long}{CUT}");
        assert_eq!(texts(vec![found(0, 6, &format!("{long}yz"))]), [cut]);
        let lines = "{\n  a: u8,\u{1b}\r\n}";
        assert_eq!(texts(vec![found(0, 6, lines)]), ["{ a: u8, }"]);
    }

    #[test]
    fn a_type_after_a_name_has_no_space_before_its_colon() {
        let padded = |label| InlayHint {
            padding_left: Some(true),
            ..found(0, 6, label)
        };
        assert_eq!(texts(vec![padded(": u16")]), [": u16"]);
        assert_eq!(texts(vec![padded("Duration")]), [" Duration"]);
    }

    #[test]
    fn too_many_hints_are_cut() {
        let answer = vec![found(0, 6, ": u16"); MAX_HINTS + 1];
        assert_eq!(texts(answer).len(), MAX_HINTS);
    }

    #[test]
    fn the_asked_lines_have_a_limit_and_stay_in_the_text() {
        let asked = at_most(LineRange {
            first: 7,
            last: u32::MAX,
        });
        assert_eq!(asked.last, 7 + MAX_HINT_LINES - 1);
        assert_eq!(at_most(EVERY_LINE), EVERY_LINE);
        let range = range_of(LineRange { first: 0, last: 0 }, TEXT);
        assert_eq!(range, Range::new(Position::new(0, 0), Position::new(0, 18)));
    }
}
