const TITLE_CHARACTERS: usize = 100;
const LINK_STARTS: [&str; 3] = ["https://", "http://", "mailto:"];
const PUNCTUATION_AFTER_A_LINK: [char; 6] = ['.', ',', ';', ':', '!', '?'];
pub(crate) const LINK_BOUNDARIES: [char; 16] = [
    ' ', '\t', '"', '\'', '`', '<', '>', '(', ')', '[', ']', '{', '}', '|', '│', '\0',
];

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

pub(crate) fn may_open(address: &str) -> bool {
    let is_clean = !address.chars().any(char::is_control);
    is_clean
        && LINK_STARTS.iter().any(|start| {
            address
                .get(..start.len())
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case(start))
                && address.len() > start.len()
        })
}

pub(crate) fn find_link(word: &str) -> Option<&str> {
    let start = LINK_STARTS
        .iter()
        .filter_map(|start| word.find(start))
        .min()?;
    let link = word[start..].trim_end_matches(PUNCTUATION_AFTER_A_LINK);
    may_open(link).then_some(link)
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

    #[test]
    fn only_web_and_mail_addresses_open() {
        for address in [
            "https://example.com",
            "HTTP://example.com/a?b=c",
            "mailto:me@example.com",
        ] {
            assert!(may_open(address), "{address}");
        }
        for address in [
            "file:///etc/passwd",
            "ssh://example.com",
            "javascript:alert(1)",
            "https://",
            "https://example.com/\u{1b}[2J",
            "tako://open",
            "",
        ] {
            assert!(!may_open(address), "{address}");
        }
    }

    #[test]
    fn a_link_in_text_ends_before_its_punctuation() {
        assert_eq!(
            find_link("https://example.com/a."),
            Some("https://example.com/a")
        );
        assert_eq!(
            find_link("url=http://localhost:3000/"),
            Some("http://localhost:3000/")
        );
        assert_eq!(find_link("example.com"), None);
        assert_eq!(find_link("file:///tmp"), None);
    }
}
