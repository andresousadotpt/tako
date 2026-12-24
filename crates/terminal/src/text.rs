const NAME_CHARACTERS: usize = 100;
const FIRST_CONTROL_PICTURE: u32 = 0x2400;
const DELETE: char = '\u{7f}';
const DELETE_PICTURE: char = '\u{2421}';

pub fn clean_name(name: &str) -> String {
    name.chars()
        .filter(|character| !character.is_control() && !changes_text_direction(*character))
        .take(NAME_CHARACTERS)
        .collect()
}

fn changes_text_direction(character: char) -> bool {
    matches!(
        character,
        '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

pub fn visible(line: &str) -> String {
    let mut shown = String::new();
    for char in line.chars() {
        push_visible(&mut shown, char);
    }
    shown
}

pub fn visible_lines(text: &str) -> String {
    let lines: Vec<String> = text.split('\n').map(visible).collect();
    lines.join("\n")
}

pub fn push_visible(piece: &mut String, char: char) {
    if char == '\t' {
        piece.push(char);
    } else if char == DELETE {
        piece.push(DELETE_PICTURE);
    } else if char.is_ascii_control() {
        piece.extend(char::from_u32(FIRST_CONTROL_PICTURE + u32::from(char)));
    } else if char.is_control() || is_hidden(char) {
        piece.push_str(&format!("<U+{:04X}>", u32::from(char)));
    } else {
        piece.push(char);
    }
}

fn is_hidden(char: char) -> bool {
    matches!(
        char,
        '\u{ad}'
            | '\u{61c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_loses_control_characters_and_what_is_too_long() {
        assert_eq!(clean_name("npm\u{1b}[31m run\n dev"), "npm[31m run dev");
        assert_eq!(clean_name("a\u{202e}b\u{61c}"), "ab");
        assert_eq!(clean_name(&"é".repeat(200)), "é".repeat(100));
    }

    #[test]
    fn each_kind_of_hidden_character_shows() {
        for (hidden, shown) in [
            ("a\u{1b}[2K", "a\u{241b}[2K"),
            ("a\u{7f}b", "a\u{2421}b"),
            ("a\u{85}b", "a<U+0085>b"),
            ("a\u{ad}b", "a<U+00AD>b"),
            ("a\u{61c}b", "a<U+061C>b"),
            ("a\u{200b}b", "a<U+200B>b"),
            ("a\u{2028}b", "a<U+2028>b"),
            ("a\u{202e}b", "a<U+202E>b"),
            ("a\u{2066}b", "a<U+2066>b"),
            ("a\u{feff}b", "a<U+FEFF>b"),
            ("a\u{e0041}b", "a<U+E0041>b"),
        ] {
            assert_eq!(visible(hidden), shown);
        }
    }

    #[test]
    fn a_text_of_many_lines_keeps_its_line_breaks() {
        assert_eq!(visible_lines("a\u{200b}\n\nb\n"), "a<U+200B>\n\nb\n");
        assert_eq!(visible("a\nb"), "a\u{240a}b");
    }

    #[test]
    fn text_you_can_see_stays_as_it_is() {
        let text = "é 字 한 😀 e\u{301}\ttab";
        assert_eq!(visible(text), text);
    }
}
