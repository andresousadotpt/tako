use gpui_component::Rope;
use gpui_component::input::{InputEdit, Position, RopeExt};
use tako_protocol::language_server::{TextEdit, TextPlace};

pub fn place_at(text: &Rope, offset: usize) -> TextPlace {
    let point = text.offset_to_point(offset);
    TextPlace {
        line: point.row as u32,
        column: point.column as u32,
    }
}

pub fn offset_of(text: &Rope, place: TextPlace) -> usize {
    let row = place.line as usize;
    if row >= text.lines_len() {
        return text.len();
    }
    let column = (place.column as usize).min(text.line_len(row));
    let whole_character = text.offset_to_point(text.line_start_offset(row) + column);
    text.point_to_offset(whole_character)
}

pub fn position_of(text: &Rope, place: TextPlace) -> Position {
    text.offset_to_position(offset_of(text, place))
}

pub fn edit_of(edit: &InputEdit, text_after: &Rope) -> TextEdit {
    TextEdit {
        start: edit.start_byte,
        old_end: edit.old_end_byte,
        text: text_after
            .slice(edit.start_byte..edit.new_end_byte)
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "// 🐙 é\nlet é = 1;\n";

    fn at(line: u32, column: u32) -> TextPlace {
        TextPlace { line, column }
    }

    #[test]
    fn a_column_counts_bytes_and_a_position_counts_characters() {
        let text = Rope::from(TEXT);
        let after_the_octopus = TEXT.find(" é").unwrap();
        assert_eq!(place_at(&text, after_the_octopus), at(0, 7));
        assert_eq!(offset_of(&text, at(0, 7)), after_the_octopus);
        assert_eq!(position_of(&text, at(0, 7)), Position::new(0, 4));
        assert_eq!(position_of(&text, at(1, 6)), Position::new(1, 5));
    }

    #[test]
    fn a_place_outside_the_text_goes_to_the_nearest_one() {
        let text = Rope::from(TEXT);
        assert_eq!(position_of(&text, at(0, 99)), Position::new(0, 6));
        assert_eq!(position_of(&text, at(0, 5)), Position::new(0, 3));
        assert_eq!(offset_of(&text, at(99, 0)), text.len());
    }
}
