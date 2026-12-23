use tako_protocol::language_server::Language;
use tako_protocol::name_match::{is_part_of_a_word, word_before};

use crate::editor::language_server::change::Change;

const AFTER_A_NAME: char = '.';
const AFTER_A_PATH: &str = "::";

pub struct Typing<'a> {
    pub change: Change,
    pub before: &'a str,
    pub after: Option<char>,
    pub language: Option<Language>,
}

impl Typing<'_> {
    pub fn opens_the_list(&self) -> bool {
        match self.change {
            Change::Typed(letter) if is_part_of_a_word(letter) => {
                self.is_at_the_end_of_a_word() && !self.is_a_number()
            }
            Change::Typed(_) => self.asks_for_a_member(),
            Change::Deleted | Change::Other => false,
        }
    }

    pub fn stays_in_the_word(&self) -> bool {
        match self.change {
            Change::Typed(letter) => is_part_of_a_word(letter),
            Change::Deleted => !word_before(self.before).is_empty() || self.asks_for_a_member(),
            Change::Other => false,
        }
    }

    fn is_at_the_end_of_a_word(&self) -> bool {
        !self.after.is_some_and(is_part_of_a_word)
    }

    fn is_a_number(&self) -> bool {
        let word = word_before(self.before);
        word.starts_with(|first: char| first.is_ascii_digit())
    }

    fn asks_for_a_member(&self) -> bool {
        if let Some(name) = self.before.strip_suffix(AFTER_A_NAME) {
            let number = word_before(name);
            let is_a_number =
                !number.is_empty() && number.chars().all(|digit| digit.is_ascii_digit());
            return !name.ends_with(AFTER_A_NAME) && !is_a_number;
        }
        self.language == Some(Language::Rust) && self.before.ends_with(AFTER_A_PATH)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(before: &str, after: Option<char>, language: Language) -> bool {
        let typing = Typing {
            change: Change::Typed(before.chars().last().unwrap()),
            before,
            after,
            language: Some(language),
        };
        typing.opens_the_list()
    }

    #[test]
    fn a_letter_a_dot_and_a_path_open_the_list() {
        for before in ["w", "await w", "wi", "this.", "call().", "a.b.", "_", "é"] {
            assert!(typed(before, None, Language::Typescript), "{before}");
        }
        assert!(typed("Duration::", None, Language::Rust));
        assert!(!typed("a::", None, Language::Typescript));
    }

    #[test]
    fn other_letters_and_numbers_dont() {
        for before in ["2", "2u", "0x1f", "3.", "..", "a ", "a:", "a(", "a;", "a\n"] {
            assert!(!typed(before, None, Language::Rust), "{before}");
        }
    }

    #[test]
    fn typing_inside_a_word_opens_nothing() {
        assert!(!typed("wi", Some('d'), Language::Rust));
        assert!(typed("wi", Some(')'), Language::Rust));
    }

    #[test]
    fn only_typing_opens_and_only_the_word_keeps_it() {
        let after = |change, before| Typing {
            change,
            before,
            after: None,
            language: Some(Language::Rust),
        };
        for change in [Change::Deleted, Change::Other] {
            assert!(!after(change, "wi").opens_the_list());
        }
        assert!(after(Change::Typed('i'), "wi").stays_in_the_word());
        assert!(after(Change::Deleted, "w").stays_in_the_word());
        assert!(after(Change::Deleted, "self.").stays_in_the_word());
        assert!(!after(Change::Deleted, "let ").stays_in_the_word());
        assert!(!after(Change::Typed('('), "wi(").stays_in_the_word());
        assert!(!after(Change::Other, "wi").stays_in_the_word());
    }
}
