mod docs;
mod imports;
mod kept;
mod names;

use lsp_types::{CompletionContext, CompletionTriggerKind};
use tako_protocol::language_server::{CompletionAsked, Language};

pub use self::docs::row_docs;
pub use self::kept::{Kept, KeptCompletion, ShownRow, Word};

const AFTER_A_NAME: &str = ".";
const AFTER_A_PATH: &str = "::";
const LAST_OF_A_PATH: &str = ":";

pub fn context(language: Language, asked: CompletionAsked, before: &str) -> CompletionContext {
    let trigger = match asked {
        CompletionAsked::Typing if before.ends_with(AFTER_A_NAME) => Some(AFTER_A_NAME),
        CompletionAsked::Typing if language == Language::Rust && before.ends_with(AFTER_A_PATH) => {
            Some(LAST_OF_A_PATH)
        }
        _ => None,
    };
    CompletionContext {
        trigger_kind: match trigger {
            Some(_) => CompletionTriggerKind::TRIGGER_CHARACTER,
            None => CompletionTriggerKind::INVOKED,
        },
        trigger_character: trigger.map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_hears_which_letter_opened_the_list() {
        let trigger = |language, asked, before| context(language, asked, before).trigger_character;
        let typing = CompletionAsked::Typing;
        let after_a_dot = trigger(Language::Typescript, typing, "this.");
        assert_eq!(after_a_dot.as_deref(), Some("."));
        let after_a_path = trigger(Language::Rust, typing, "Duration::");
        assert_eq!(after_a_path.as_deref(), Some(":"));
        assert_eq!(trigger(Language::Typescript, typing, "a::"), None);
        assert_eq!(trigger(Language::Rust, typing, "Du"), None);
        assert_eq!(trigger(Language::Rust, CompletionAsked::Key, "self."), None);
    }
}
