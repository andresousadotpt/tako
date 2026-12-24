use lsp_types::Range;

use super::*;
use crate::language_servers::documents::to_position;

const CODE: &str = "let é = \"🐙\"; b\nlet c = 1;\n";

struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % most
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            let other = self.below(last + 1);
            items.swap(last, other);
        }
    }
}

fn range(start: (u32, u32), end: (u32, u32)) -> Range {
    Range::new(Position::new(start.0, start.1), Position::new(end.0, end.1))
}

fn edit(start: (u32, u32), end: (u32, u32), text: &str) -> TextEdit {
    TextEdit::new(range(start, end), text.to_string())
}

fn position_at(text: &str, offset: usize) -> Position {
    let line_start = text[..offset].rfind('\n').map_or(0, |end| end + 1);
    let line = u32::try_from(text[..offset].matches('\n').count()).unwrap();
    let column = u32::try_from(offset - line_start).unwrap();
    to_position(text, TextPlace { line, column })
}

fn random_edits(dice: &mut Dice, text: &str) -> (Vec<TextEdit>, String) {
    let new_texts = ["", "x", "🐙 é", "a\nb", "\n"];
    let mut places: Vec<usize> = text
        .char_indices()
        .map(|(start, _)| start)
        .filter(|start| !text[..*start].ends_with('\r'))
        .collect();
    places.push(text.len());
    let (mut edits, mut expected, mut at) = (Vec::new(), String::new(), 0);
    let mut next = dice.below(4);
    while next < places.len() {
        let end = (next + dice.below(4)).min(places.len() - 1);
        let (start, stop) = (places[next], places[end]);
        let new = new_texts[dice.below(new_texts.len())];
        expected.push_str(&text[at..start]);
        expected.push_str(new);
        at = stop;
        let range = Range::new(position_at(text, start), position_at(text, stop));
        edits.push(TextEdit::new(range, new.to_string()));
        next = end + 1 + dice.below(5);
    }
    expected.push_str(&text[at..]);
    (edits, expected)
}

#[test]
fn random_edits_in_random_order_give_the_same_text() {
    let mut dice = Dice(151);
    for round in 0..500 {
        let (mut edits, expected) = random_edits(&mut dice, CODE);
        dice.shuffle(&mut edits);
        let edits = span_edits(edits, CODE).unwrap();
        assert!(edits.is_sorted_by_key(|edit| edit.span.start), "{round}");
        assert_eq!(applied(CODE, &edits), expected, "{round}");
    }
}

#[test]
fn a_text_with_windows_line_ends_keeps_them() {
    let windows = CODE.replace('\n', "\r\n");
    let mut dice = Dice(152);
    for round in 0..500 {
        let (mut edits, expected) = random_edits(&mut dice, &windows);
        dice.shuffle(&mut edits);
        let edits = span_edits(edits, &windows).unwrap();
        let expected = expected.replace("\r\n", "\n").replace('\n', "\r\n");
        assert_eq!(applied(&windows, &edits), expected, "{round}");
    }
}

#[test]
fn windows_line_ends_in_an_edit_follow_the_text() {
    let new = |text| {
        let edits = vec![edit((0, 0), (0, 0), "a\r\nb\n")];
        span_edits(edits, text).unwrap()[0].text.clone()
    };
    assert_eq!(new("one\ntwo\n"), "a\nb\n");
    assert_eq!(new("one\r\ntwo\r\n"), "a\r\nb\r\n");
}

#[test]
fn a_place_after_an_emoji_counts_in_bytes() {
    let edits = span_edits(vec![edit((0, 14), (0, 15), "d")], CODE).unwrap();
    assert_eq!(applied(CODE, &edits), CODE.replace("; b", "; d"));
}

#[test]
fn edits_that_overlap_are_refused() {
    let overlap = |edits| span_edits(edits, CODE).unwrap_err();
    let word = edit((1, 0), (1, 5), "a");
    let inside = edit((1, 2), (1, 2), "b");
    assert_eq!(overlap(vec![inside, word.clone()]), BadSpans::Overlap);
    assert_eq!(overlap(vec![word.clone(), word.clone()]), BadSpans::Overlap);
    let next_to_it = edit((1, 5), (1, 6), "b");
    let edits = span_edits(vec![next_to_it, word], CODE).unwrap();
    assert_eq!(applied(CODE, &edits), CODE.replace("let c ", "ab"));
}

#[test]
fn edits_at_one_place_keep_the_servers_order() {
    let at = |text| edit((1, 0), (1, 0), text);
    let edits = span_edits(vec![at("a"), at("b"), at("c")], CODE).unwrap();
    assert_eq!(applied(CODE, &edits), CODE.replace("let c", "abclet c"));
}

#[test]
fn an_edit_must_be_in_the_text() {
    for wrong in [
        edit((9, 0), (9, 0), "a"),
        edit((3, 1), (3, 1), "a"),
        edit((1, 3), (1, 1), "a"),
    ] {
        let refused = span_edits(vec![wrong], CODE).unwrap_err();
        assert_eq!(refused, BadSpans::NotInTheText);
    }
    let whole = span_edits(vec![edit((0, 0), (3, 0), "a")], CODE).unwrap();
    assert_eq!(applied(CODE, &whole), "a");
}

#[test]
fn a_file_that_gets_too_big_is_refused() {
    let big = "a".repeat(MAX_TEXT_BYTES);
    let refused = span_edits(vec![edit((0, 0), (0, 0), "a")], &big).unwrap_err();
    assert_eq!(refused, BadSpans::TooBig);
    assert!(span_edits(vec![edit((0, 0), (0, 1), "b")], &big).is_ok());
}
