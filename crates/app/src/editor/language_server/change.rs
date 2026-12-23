use gpui_component::Rope;
use gpui_component::input::InputEdit;

const FAR_ENOUGH: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Typed(char),
    Deleted,
    Other,
}

impl Change {
    pub fn of(edits: &[(InputEdit, Rope)], caret: usize) -> Change {
        let [(edit, after)] = edits else {
            return Change::Other;
        };
        if edit.new_end_byte == edit.start_byte {
            return Change::Deleted;
        }
        if !(edit.start_byte..=edit.new_end_byte).contains(&caret) {
            return Change::Other;
        }
        let mut typed = after.slice(edit.start_byte..caret).chars();
        match (typed.next(), typed.next()) {
            (Some(letter), None) => Change::Typed(letter),
            _ => Change::Other,
        }
    }
}

pub fn line_before(text: &Rope, caret: usize) -> String {
    let letters = text.chars_at(caret).reversed();
    let letters = letters.take_while(|letter| *letter != '\n');
    let backwards: Vec<char> = letters.take(FAR_ENOUGH).collect();
    backwards.into_iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use gpui_component::input::Point;

    use super::*;

    fn change(text: &str, start: usize, old_end: usize, new_end: usize, caret: usize) -> Change {
        let edit = InputEdit {
            start_byte: start,
            old_end_byte: old_end,
            new_end_byte: new_end,
            start_position: Point::new(0, start),
            old_end_position: Point::new(0, old_end),
            new_end_position: Point::new(0, new_end),
        };
        Change::of(&[(edit, Rope::from(text))], caret)
    }

    #[test]
    fn one_letter_before_the_caret_is_typed() {
        assert_eq!(change("ab", 1, 1, 2, 2), Change::Typed('b'));
        assert_eq!(change("aé", 1, 1, 3, 3), Change::Typed('é'));
        assert_eq!(change("call()", 4, 4, 6, 5), Change::Typed('('));
        assert_eq!(change("abc", 1, 1, 3, 3), Change::Other);
        assert_eq!(change("a", 1, 2, 1, 1), Change::Deleted);
        assert_eq!(change("ab", 1, 1, 2, 0), Change::Other);
        assert_eq!(Change::of(&[], 0), Change::Other);
    }

    #[test]
    fn the_line_before_the_caret_is_short() {
        let text = Rope::from("one\n  é two");
        assert_eq!(line_before(&text, text.len()), "  é two");
        let long = Rope::from("a".repeat(FAR_ENOUGH * 2));
        assert_eq!(line_before(&long, long.len()).len(), FAR_ENOUGH);
    }
}
