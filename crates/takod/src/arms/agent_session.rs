const MAX_CHARS: usize = 200;
const MARKS: [char; 4] = ['-', '_', '.', ':'];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSessionId(String);

impl AgentSessionId {
    pub fn parse(text: &str) -> Option<AgentSessionId> {
        let starts_well = text.starts_with(|first: char| first.is_ascii_alphanumeric());
        let fits = starts_well && text.len() <= MAX_CHARS && text.chars().all(is_allowed);
        fits.then(|| AgentSessionId(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_allowed(character: char) -> bool {
    character.is_ascii_alphanumeric() || MARKS.contains(&character)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(text: &str) -> bool {
        AgentSessionId::parse(text).is_some()
    }

    #[test]
    fn takes_the_ids_agents_send() {
        for id in [
            "0199a2f4-7c1e-7d1a-9a40-3b2f0c8e51d2",
            "3f0c8e51-9a40-4b2f-8d1a-7c1e0199a2f4",
            "fake-session",
            "ses_01:main.2",
            "7",
        ] {
            assert_eq!(AgentSessionId::parse(id).unwrap().as_str(), id);
        }
    }

    #[test]
    fn starts_with_a_letter_or_a_digit() {
        for id in ["", "-a", "_a", ".a", ":a"] {
            assert!(!fits(id), "{id}");
        }
    }

    #[test]
    fn holds_only_letters_digits_and_four_marks() {
        for id in ["a b", "a/b", "a\n", "a=b", "a\u{e9}", "a{b}"] {
            assert!(!fits(id), "{id}");
        }
    }

    #[test]
    fn has_200_characters_at_most() {
        assert!(fits(&"a".repeat(200)));
        assert!(!fits(&"a".repeat(201)));
    }
}
