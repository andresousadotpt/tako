use std::io;
use std::path::{Path, PathBuf};

use crate::atomic;

const NO_WORDS: &str = "note";
const WORDS_IN_A_NAME: usize = 6;
const MOST_LETTERS_IN_A_NAME: usize = 60;

pub fn create(folder: &Path, name: &str, contents: &str) -> io::Result<PathBuf> {
    let first = name.to_string();
    let names = std::iter::once(first).chain((2..).map(|number| format!("{name}-{number}")));
    for name in names {
        let path = folder.join(format!("{name}.md"));
        if atomic::create_if_missing(&path, contents.as_bytes())? {
            return Ok(path);
        }
    }
    unreachable!("the names never end")
}

pub fn name_from(text: &str) -> String {
    let words = text
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(WORDS_IN_A_NAME)
        .map(str::to_lowercase);
    let name: String = words.collect::<Vec<_>>().join("-");
    let short: String = name.chars().take(MOST_LETTERS_IN_A_NAME).collect();
    match short.trim_end_matches('-') {
        "" => NO_WORDS.to_string(),
        some => some.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_never_leaves_the_folder() {
        assert_eq!(name_from("../../.ssh/config"), "ssh-config");
        assert_eq!(name_from("???"), NO_WORDS);
        assert_eq!(name_from(&"a".repeat(500)).len(), MOST_LETTERS_IN_A_NAME);
        assert_eq!(name_from("Porquê é que falhou"), "porquê-é-que-falhou");
    }

    #[test]
    fn a_name_in_use_gets_a_number() {
        let folder = tempfile::tempdir().unwrap();
        let first = create(folder.path(), "the-key", "one").unwrap();
        let second = create(folder.path(), "the-key", "two").unwrap();
        assert!(first.ends_with("the-key.md"));
        assert!(second.ends_with("the-key-2.md"));
        assert_eq!(std::fs::read_to_string(first).unwrap(), "one");
    }
}
