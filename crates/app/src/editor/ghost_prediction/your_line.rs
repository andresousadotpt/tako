use gpui_component::Rope;
use gpui_component::input::{InputEdit, RopeExt};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YourLine {
    pub line: usize,
    pub was: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edited {
    OneLine(usize),
    NewLine,
    Something,
}

impl Edited {
    pub fn by(edits: &[(InputEdit, Rope)], caret_line: usize) -> Edited {
        let [(edit, after)] = edits else {
            return Edited::Something;
        };
        let line = edit.start_position.row;
        let ends_there = edit.old_end_position.row == line;
        if ends_there && edit.new_end_position.row == line && caret_line == line {
            return Edited::OneLine(line);
        }
        let new = after.slice(edit.start_byte..edit.new_end_byte);
        if ends_there && new.chars().next() == Some('\n') {
            Edited::NewLine
        } else {
            Edited::Something
        }
    }
}

pub fn line_after(line: usize, edits: &[(InputEdit, Rope)]) -> Option<usize> {
    edits
        .iter()
        .try_fold(line, |line, (edit, _)| after_one(line, edit))
}

fn after_one(line: usize, edit: &InputEdit) -> Option<usize> {
    let (start, old_end) = (edit.start_position, edit.old_end_position);
    let new_end = edit.new_end_position;
    let is_above = (start.row, start.column) <= (line, 0);
    let ends_above = (old_end.row, old_end.column) <= (line, 0);
    match (is_above, ends_above) {
        (true, true) => Some(line - old_end.row + new_end.row),
        (true, false) if start.row < line => None,
        _ => Some(line),
    }
}

pub fn text_of(text: &Rope, line: usize) -> Option<String> {
    if line >= text.lines_len() {
        return None;
    }
    let start = text.line_start_offset(line);
    let line = text.slice(start..start + text.line_len(line)).to_string();
    Some(line.trim_end_matches(['\n', '\r']).to_string())
}

pub fn lines_around(text: &Rope, line: usize, above: usize, below: usize) -> (String, String) {
    let join = |lines: std::ops::Range<usize>| {
        let lines: Vec<String> = lines.filter_map(|line| text_of(text, line)).collect();
        lines.join("\n")
    };
    let last = text.lines_len().min(line + 1 + below);
    (
        join(line.saturating_sub(above)..line),
        join(line + 1..last.max(line + 1)),
    )
}

pub fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

pub fn is_worth_asking(line: &str) -> bool {
    line.chars().any(char::is_alphanumeric)
}

pub fn are_the_same(yours: &str, theirs: &str) -> bool {
    let letters = |line: &str| -> String { line.split_whitespace().collect() };
    letters(yours) == letters(theirs)
}

#[cfg(test)]
mod tests {
    use gpui_component::input::Point;

    use super::*;

    fn edit(before: &str, start: usize, old_end: usize, new: &str) -> (InputEdit, Rope) {
        let after = format!("{}{new}{}", &before[..start], &before[old_end..]);
        let point = |text: &str, at: usize| {
            let up_to = &text[..at];
            let column = up_to.len() - up_to.rfind('\n').map_or(0, |line_end| line_end + 1);
            Point::new(up_to.matches('\n').count(), column)
        };
        let new_end = start + new.len();
        let edit = InputEdit {
            start_byte: start,
            old_end_byte: old_end,
            new_end_byte: new_end,
            start_position: point(before, start),
            old_end_position: point(before, old_end),
            new_end_position: point(&after, new_end),
        };
        (edit, Rope::from(after.as_str()))
    }

    #[test]
    fn typing_enter_and_a_paste_are_told_apart() {
        let by = |start, old_end, new, caret| {
            Edited::by(&[edit("one\ntwo\n", start, old_end, new)], caret)
        };
        assert_eq!(by(7, 7, "!", 1), Edited::OneLine(1));
        assert_eq!(by(4, 7, "", 1), Edited::OneLine(1));
        assert_eq!(by(7, 7, "\n    ", 2), Edited::NewLine);
        assert_eq!(by(7, 7, "a\nb\n", 3), Edited::Something);
        assert_eq!(by(2, 5, "", 0), Edited::Something);
        assert_eq!(by(7, 7, "!", 0), Edited::Something);
        let twice = [edit("a\nb", 0, 0, "x"), edit("xa\nb", 3, 3, "x")];
        assert_eq!(Edited::by(&twice, 0), Edited::Something);
    }

    #[test]
    fn a_line_is_followed_through_edits_around_it() {
        let after =
            |start, old_end, new| line_after(1, &[edit("one\ntwo\nsix\n", start, old_end, new)]);
        assert_eq!(after(0, 0, "a\nb\n"), Some(3));
        assert_eq!(after(4, 4, "\n"), Some(2));
        assert_eq!(after(5, 5, "\n"), Some(1));
        assert_eq!(after(7, 7, "\n"), Some(1));
        assert_eq!(after(8, 11, "9"), Some(1));
        assert_eq!(after(0, 4, ""), Some(0));
        assert_eq!(after(2, 6, ""), None);
    }

    #[test]
    fn the_lines_around_leave_yours_out() {
        let text = Rope::from("a\nb\nyours\nc\nd");
        let around = |above, below| lines_around(&text, 2, above, below);
        assert_eq!(around(60, 20), ("a\nb".to_string(), "c\nd".to_string()));
        assert_eq!(around(1, 1), ("b".to_string(), "c".to_string()));
        let (_, nothing) = lines_around(&text, 4, 1, 20);
        assert_eq!(nothing, "");
        assert_eq!(text_of(&text, 5), None);
    }

    #[test]
    fn only_spaces_make_no_difference() {
        assert!(are_the_same("  retry( 3 )", "retry(3)"));
        assert!(!are_the_same("retry(3)", "retry(4)"));
        assert!(is_worth_asking("  }  else {") && !is_worth_asking("  });"));
        assert_eq!(indent_of("\t  a b"), "\t  ");
    }
}
