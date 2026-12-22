const TITLE_CHARACTERS: usize = 100;

pub(crate) fn clean_title(title: &str) -> String {
    title
        .chars()
        .filter(|character| !character.is_control() && !changes_text_direction(*character))
        .take(TITLE_CHARACTERS)
        .collect()
}

fn changes_text_direction(character: char) -> bool {
    matches!(
        character,
        '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_loses_control_characters_and_what_is_too_long() {
        assert_eq!(clean_title("npm\u{1b}[31m run\n dev"), "npm[31m run dev");
        assert_eq!(clean_title("a\u{202e}b"), "ab");
        assert_eq!(clean_title(&"é".repeat(200)), "é".repeat(100));
    }
}
