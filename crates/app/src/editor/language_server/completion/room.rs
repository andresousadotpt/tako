use gpui::{App, Pixels, px};

use crate::editor::language_server::letters::letter_width;

const WIDEST: Pixels = px(320.);
const NARROWEST: Pixels = px(120.);
const GAP: Pixels = px(4.);
const FROM_THE_EDGE: Pixels = px(8.);
const AROUND_A_ROW: Pixels = px(26.);
const AROUND_THE_DOCS: Pixels = px(18.);
const FONT: Pixels = px(14.);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub width: Pixels,
    pub docs_go: DocsGo,
    pub letters_in_a_row: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocsGo {
    Beside,
    Under { letters: usize },
}

impl Room {
    pub fn right_of(caret: Pixels, window_width: Pixels, cx: &App) -> Room {
        Room::with_letters(caret, window_width, letter_width(FONT, cx))
    }

    fn with_letters(caret: Pixels, window_width: Pixels, letter: Pixels) -> Room {
        let left = caret - GAP;
        let width = (window_width - left - FROM_THE_EDGE).clamp(NARROWEST, WIDEST);
        let fit = |room: Pixels| (room / letter).max(0.) as usize;
        let ends_at = left + (WIDEST + GAP) * 2.;
        Room {
            width,
            letters_in_a_row: fit(width - AROUND_A_ROW),
            docs_go: if ends_at <= window_width {
                DocsGo::Beside
            } else {
                DocsGo::Under {
                    letters: fit(width - AROUND_THE_DOCS),
                }
            },
        }
    }
}

pub fn shortened(text: &str, letters: usize) -> String {
    if text.chars().count() <= letters {
        return text.to_string();
    }
    let kept: String = text.chars().take(letters.saturating_sub(1)).collect();
    if kept.is_empty() {
        return kept;
    }
    format!("{}…", kept.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTER: Pixels = px(8.4);

    #[test]
    fn a_wide_window_has_room_for_the_docs_beside_the_list() {
        let room = Room::with_letters(px(400.), px(1440.), LETTER);
        assert_eq!(room.docs_go, DocsGo::Beside);
        assert_eq!((room.width, room.letters_in_a_row), (px(320.), 35));
    }

    #[test]
    fn the_list_stays_in_the_window() {
        let room = Room::with_letters(px(1204.), px(1440.), LETTER);
        assert_eq!(room.width, px(232.));
        assert_eq!(room.docs_go, DocsGo::Under { letters: 25 });
        let at_the_edge = Room::with_letters(px(1430.), px(1440.), LETTER);
        assert_eq!(at_the_edge.width, NARROWEST);
    }

    #[test]
    fn a_text_that_is_too_long_ends_with_three_dots() {
        assert_eq!(shortened("number", 6), "number");
        assert_eq!(shortened("numbers", 6), "numbe…");
        assert_eq!(shortened("one two", 5), "one…");
        assert_eq!(shortened("one", 0), "");
        assert_eq!(shortened("éééé", 3), "éé…");
    }
}
