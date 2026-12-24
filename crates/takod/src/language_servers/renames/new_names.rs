use tako_protocol::language_server::Language;
use tako_protocol::name_match::is_part_of_a_word;

const RAW: &str = "r#";
const LIFETIME: &str = "'";
const PRIVATE: &str = "#";
const RESERVED_IN_TYPESCRIPT: [&str; 38] = [
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "new",
    "null",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "let",
];

pub fn why_it_isnt_a_name(language: Language, old: &str, new: &str) -> Option<String> {
    let mark = [RAW, LIFETIME, PRIVATE]
        .into_iter()
        .find(|mark| old.starts_with(mark));
    let without = |name: &str| {
        let mark = mark.unwrap_or(RAW);
        name.strip_prefix(mark).unwrap_or(name).to_string()
    };
    if !is_a_name(language, &without(old)) {
        return None;
    }
    let name = without(new);
    let starts_with_a_number = name
        .chars()
        .next()
        .is_some_and(|letter| letter.is_numeric());
    if starts_with_a_number {
        return Some(format!(
            "“{new}” isn't a name. A name can't start with a number."
        ));
    }
    (!is_a_name(language, &name)).then(|| format!("“{new}” isn't a name."))
}

fn is_a_name(language: Language, name: &str) -> bool {
    let is_allowed =
        |letter| is_part_of_a_word(letter) && (letter != '$' || language == Language::Typescript);
    let is_reserved = language == Language::Typescript && RESERVED_IN_TYPESCRIPT.contains(&name);
    !name.is_empty()
        && name.chars().all(is_allowed)
        && !name.starts_with(char::is_numeric)
        && !is_reserved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_letters_numbers_and_no_number_first() {
        for language in [Language::Rust, Language::Typescript] {
            let why = |new| why_it_isnt_a_name(language, "sleep", new);
            assert_eq!(why("pause"), None);
            assert_eq!(why("élan_2"), None);
            assert_eq!(
                why("2pause").unwrap(),
                "“2pause” isn't a name. A name can't start with a number."
            );
            for wrong in ["", "a b", "a-b", "a;b", "a\nb"] {
                assert_eq!(why(wrong).unwrap(), format!("“{wrong}” isn't a name."));
            }
        }
    }

    #[test]
    fn each_language_has_its_own_names() {
        let rust = |old, new| why_it_isnt_a_name(Language::Rust, old, new);
        assert_eq!(rust("sleep", "r#fn"), None);
        assert_eq!(rust("'a", "'b"), None);
        assert_eq!(rust("sleep", "$a"), Some("“$a” isn't a name.".to_string()));
        let typescript = |old, new| why_it_isnt_a_name(Language::Typescript, old, new);
        assert_eq!(typescript("$a", "$b"), None);
        assert_eq!(typescript("#a", "#b"), None);
        assert!(typescript("a", "class").is_some());
    }

    #[test]
    fn a_name_in_quotes_can_be_any_text() {
        let quoted = why_it_isnt_a_name(Language::Typescript, "max-delay", "min-delay");
        assert_eq!(quoted, None);
    }
}
