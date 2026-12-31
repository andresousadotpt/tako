use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use super::LEARNER_FOLDER;
use crate::atomic;
use crate::trust::record::create_folder;

const CONCEPTS_FILE: &str = "concepts.json";
const PUNCTUATION: [char; 14] = [
    '.', ',', ':', ';', '!', '?', '(', ')', '[', ']', '"', '\'', '`', '*',
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Concept {
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub other_names: Vec<String>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Concepts {
    #[serde(default)]
    pub concepts: Vec<Concept>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key(String);

impl Key {
    pub fn of(name: &str) -> Key {
        let letters = name.chars().filter(|own| !own.is_whitespace());
        let joined: String = letters.filter(|own| *own != '-').collect();
        Key(joined.to_lowercase())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Concept {
    pub fn keys(&self) -> HashSet<Key> {
        let names = self.other_names.iter().chain([&self.name]);
        names
            .map(|name| Key::of(name))
            .filter(|key| !key.is_empty())
            .collect()
    }
}

impl Concepts {
    pub fn file(home: &Path) -> PathBuf {
        home.join(LEARNER_FOLDER).join(CONCEPTS_FILE)
    }

    pub fn read(home: &Path) -> io::Result<Concepts> {
        match fs::read_to_string(Concepts::file(home)) {
            Ok(text) => Ok(serde_json::from_str(&text)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Concepts::default()),
            Err(error) => Err(error),
        }
    }

    pub fn read_or_none(home: &Path) -> Concepts {
        Concepts::read(home)
            .inspect_err(|error| tracing::warn!(%error, "can't read the concepts"))
            .unwrap_or_default()
    }

    pub fn write(&self, home: &Path) -> io::Result<()> {
        let file = Concepts::file(home);
        file.parent().map(create_folder).transpose()?;
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        atomic::replace_file(&file, text.as_bytes())
    }

    pub fn find(&self, name: &str) -> Option<&Concept> {
        let wanted = Key::of(name);
        self.concepts
            .iter()
            .find(|own| own.keys().contains(&wanted))
    }

    pub fn find_or_make(&mut self, name: &str, about: &str) -> String {
        if let Some(own) = self.find(name) {
            return own.name.clone();
        }
        self.concepts.push(Concept {
            name: name.to_string(),
            about: about.to_string(),
            other_names: Vec::new(),
        });
        name.to_string()
    }

    pub fn about(&self, name: &str) -> Option<String> {
        let about = self.find(name)?.about.trim();
        (!about.is_empty()).then(|| about.to_string())
    }

    pub fn keys_of(&self, name: &str) -> HashSet<Key> {
        self.find(name)
            .map_or_else(|| HashSet::from([Key::of(name)]), Concept::keys)
    }

    pub fn named_in(&self, prompt: &str) -> Vec<&Concept> {
        let words: Vec<&str> = prompt
            .split_whitespace()
            .map(|word| word.trim_matches(PUNCTUATION))
            .collect();
        let is_named = |own: &&Concept| {
            let names = own.other_names.iter().chain([&own.name]);
            names.into_iter().any(|name| is_in(name, &words))
        };
        self.concepts.iter().filter(is_named).collect()
    }
}

fn is_in(name: &str, words: &[&str]) -> bool {
    let wanted = Key::of(name);
    let longest = name.split([' ', '-']).count();
    !wanted.is_empty()
        && (1..=longest).any(|length| {
            let mut runs = words.windows(length);
            runs.any(|run| Key::of(&run.concat()) == wanted)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn concepts() -> Concepts {
        let concept = |name: &str, other_names: &[&str]| Concept {
            name: name.to_string(),
            about: String::new(),
            other_names: other_names.iter().map(ToString::to_string).collect(),
        };
        Concepts {
            concepts: vec![
                concept("OAuth", &["authorization code flow"]),
                concept("C", &[]),
                concept("event loop", &[]),
            ],
        }
    }

    fn named(prompt: &str) -> Vec<String> {
        let all = concepts();
        let named = all.named_in(prompt).into_iter();
        named.map(|own| own.name.clone()).collect()
    }

    #[test]
    fn case_spaces_and_hyphens_make_no_new_concept() {
        let mut all = concepts();
        for name in ["oauth", "O-Auth", "o auth", "Authorization-Code Flow"] {
            assert_eq!(all.find_or_make(name, ""), "OAuth", "{name}");
        }
        assert_eq!(all.find_or_make("OAuth2", "The next one"), "OAuth2");
        assert_eq!(all.concepts.len(), 4);
    }

    #[test]
    fn a_prompt_names_a_concept_in_whole_words() {
        assert_eq!(named("How does o-auth work?"), ["OAuth"]);
        assert_eq!(named("What's an event-loop, and `C`?"), ["C", "event loop"]);
        assert_eq!(named("Explain the Event Loop."), ["event loop"]);
        assert_eq!(named("Teach me C++ and oauthlib"), [""; 0]);
    }

    #[test]
    fn a_file_nobody_can_read_isnt_written_over() {
        let home = tempfile::tempdir().unwrap();
        concepts().write(home.path()).unwrap();
        assert_eq!(Concepts::read(home.path()).unwrap(), concepts());
        fs::write(Concepts::file(home.path()), "{ concepts:").unwrap();
        assert!(Concepts::read(home.path()).is_err());
        assert_eq!(Concepts::read_or_none(home.path()), Concepts::default());
    }
}
