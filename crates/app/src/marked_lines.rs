use std::iter;

use gpui_component::diff::DiffLinePosition;
use tako_terminal::{VisibleChar, visible_chars};

use crate::story_files::LineKind;

pub const MOST_ROWS: usize = 20;

const MOST_COLUMNS: usize = 400;
const TAB_STOP: usize = 4;
const CUT: char = '…';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkedLine {
    pub line: DiffLinePosition,
    pub kind: LineKind,
    pub more_below: usize,
    pieces: Vec<Piece>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub is_mark: bool,
}

pub fn marked_lines<'a>(
    changed: impl Iterator<Item = (DiffLinePosition, LineKind, &'a str)>,
) -> Vec<MarkedLine> {
    let mut marked: Vec<MarkedLine> = Vec::new();
    for (line, kind, text) in changed {
        let Some(first_mark) = first_hidden(text) else {
            continue;
        };
        if marked.len() < MOST_ROWS {
            marked.push(MarkedLine {
                line,
                kind,
                more_below: 0,
                pieces: pieces_around(first_mark, text),
            });
        } else if let Some(last) = marked.last_mut() {
            last.more_below += 1;
        }
    }
    marked
}

fn first_hidden(text: &str) -> Option<usize> {
    let is_plain = |byte: u8| byte == b'\t' || byte == b' ' || byte.is_ascii_graphic();
    if text.bytes().all(is_plain) {
        return None;
    }
    let mut letters = text.chars().zip(visible_chars(text));
    letters.position(|(letter, shown)| is_marked(letter, &shown))
}

fn is_marked(letter: char, shown: &VisibleChar) -> bool {
    !matches!(shown, VisibleChar::AsItIs(same) if *same == letter)
}

fn pieces_around(first_mark: usize, text: &str) -> Vec<Piece> {
    let letters = text
        .chars()
        .zip(visible_chars(text))
        .skip(first_mark.saturating_sub(MOST_COLUMNS))
        .take(MOST_COLUMNS * 2);
    let mut pieces = Vec::new();
    let mut piece = Piece::default();
    let mut column = 0;
    for (letter, shown) in letters {
        let is_mark = is_marked(letter, &shown);
        if piece.is_mark != is_mark {
            pieces.push(piece);
            piece = Piece {
                is_mark,
                ..Piece::default()
            };
        }
        if letter == '\t' {
            let spaces = TAB_STOP - column % TAB_STOP;
            piece.text.extend(iter::repeat_n(' ', spaces));
            column += spaces;
        } else {
            shown.push_to(&mut piece.text);
            column += 1;
        }
    }
    pieces.push(piece);
    pieces.retain(|piece| !piece.text.is_empty());
    pieces
}

impl MarkedLine {
    pub fn pieces_in(&self, columns: usize) -> Vec<Piece> {
        let columns = columns.min(MOST_COLUMNS);
        let marks_at = self.pieces.iter().position(|piece| piece.is_mark);
        let (before, from_the_mark) = self.pieces.split_at(marks_at.unwrap_or_default());
        let code: String = before.iter().map(|piece| piece.text.as_str()).collect();
        let mark = from_the_mark.first().map_or(0, Piece::columns);
        let code_columns = code.chars().count();
        let code = if code_columns + mark <= columns {
            code
        } else {
            let kept = columns * 2 / 5;
            let end = code.chars().skip(code_columns.saturating_sub(kept));
            iter::once(CUT).chain(end).collect()
        };
        let code = Piece {
            text: code,
            is_mark: false,
        };
        let mut room = columns;
        iter::once(&code)
            .chain(from_the_mark)
            .map(|piece| piece.first_columns(&mut room))
            .filter(|piece| !piece.text.is_empty())
            .collect()
    }
}

impl Piece {
    fn columns(&self) -> usize {
        self.text.chars().count()
    }

    fn first_columns(&self, room: &mut usize) -> Piece {
        let text: String = self.text.chars().take(*room).collect();
        *room -= text.chars().count();
        Piece {
            text,
            is_mark: self.is_mark,
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_component::diff::DiffSide;

    use super::*;

    const WIDE: usize = 200;

    fn marked(texts: &[&str]) -> Vec<MarkedLine> {
        let position = |number| DiffLinePosition::new("a.ts", DiffSide::Modified, number);
        let lines = texts.iter().enumerate();
        marked_lines(lines.map(|(number, text)| (position(number + 1), LineKind::Added, *text)))
    }

    fn shown_in(columns: usize, text: &str) -> String {
        let marked = marked(&[text]);
        let pieces = marked[0].pieces_in(columns).into_iter();
        pieces
            .map(|piece| {
                if piece.is_mark {
                    format!("[{}]", piece.text)
                } else {
                    piece.text
                }
            })
            .collect()
    }

    #[test]
    fn only_a_line_with_hidden_characters_gets_a_row() {
        let lines = marked(&[
            "const tries = 3",
            "\tconst é = '👨\u{200d}👩'",
            "const key\u{200b} = 1",
            "",
        ]);
        let numbers: Vec<usize> = lines.iter().map(|line| line.line.line()).collect();
        assert_eq!(numbers, [3]);
    }

    #[test]
    fn each_mark_is_its_own_piece() {
        assert_eq!(
            shown_in(WIDE, "'user\u{202e}') return \u{2066}// only"),
            "'user[<U+202E>]') return [<U+2066>]// only"
        );
        assert_eq!(shown_in(WIDE, "\u{feff}import"), "[<U+FEFF>]import");
        assert_eq!(shown_in(WIDE, "a\u{1b}[2K"), "a[\u{241b}][2K");
    }

    #[test]
    fn a_tab_takes_the_room_it_has_in_the_code() {
        assert_eq!(shown_in(WIDE, "\ta\tb\u{200b}"), "    a   b[<U+200B>]");
    }

    #[test]
    fn a_long_line_starts_close_to_its_first_mark() {
        let long = format!("{}Send it again \u{200b}with a new key", "x".repeat(90));
        let shown = shown_in(40, &long);
        assert_eq!(shown, "…xxSend it again [<U+200B>]with a new key");
    }

    #[test]
    fn no_piece_goes_past_the_room() {
        let long = format!("a\u{200b}{}", "b".repeat(5_000));
        let pieces = marked(&[&long])[0].pieces_in(50);
        assert_eq!(pieces.iter().map(Piece::columns).sum::<usize>(), 50);
        let far = format!("{}\u{200b}", "b".repeat(5_000));
        assert!(shown_in(50_000, &far).starts_with('…'));
    }

    #[test]
    fn after_twenty_rows_the_last_one_counts_the_rest() {
        let texts = ["\u{200c}"; 32];
        let lines = marked(&texts);
        assert_eq!(lines.len(), MOST_ROWS);
        assert_eq!(lines[MOST_ROWS - 1].more_below, 12);
        assert!(
            lines[..MOST_ROWS - 1]
                .iter()
                .all(|line| line.more_below == 0)
        );
        assert_eq!(marked(&texts[..MOST_ROWS])[MOST_ROWS - 1].more_below, 0);
    }
}
