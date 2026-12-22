const NAME_CHARACTERS: usize = 100;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_loses_control_characters_and_what_is_too_long() {
        assert_eq!(clean_name("npm\u{1b}[31m run\n dev"), "npm[31m run dev");
        assert_eq!(clean_name("a\u{202e}b\u{61c}"), "ab");
        assert_eq!(clean_name(&"é".repeat(200)), "é".repeat(100));
    }
}
