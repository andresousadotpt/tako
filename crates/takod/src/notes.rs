use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tako_protocol::storage::RepoId;
use time::OffsetDateTime;

use crate::{atomic, timestamp};

const NOTES: &str = "notes";
const NO_WORDS: &str = "note";
const WORDS_IN_A_NAME: usize = 6;
const MOST_LETTERS_IN_A_NAME: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WrittenBy {
    You,
}

#[derive(Debug, Serialize)]
struct Head<'a> {
    by: WrittenBy,
    at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    repo: Option<&'a RepoId>,
}

#[derive(Debug)]
pub struct NewNote<'a> {
    pub by: WrittenBy,
    pub repo: Option<&'a RepoId>,
    pub text: &'a str,
}

pub fn save(home: &Path, note: &NewNote, at: OffsetDateTime) -> io::Result<PathBuf> {
    let head = Head {
        by: note.by,
        at: timestamp::of(at),
        repo: note.repo,
    };
    let head = serde_saphyr::to_string(&head).map_err(io::Error::other)?;
    let contents = format!("---\n{head}---\n\n{}\n", note.text.trim());
    let name = format!("{}-{}", at.date(), short_name(note.text));
    let folder = home.join(NOTES);
    let names = std::iter::once(name.clone()).chain((2..).map(|number| format!("{name}-{number}")));
    for name in names {
        let path = folder.join(format!("{name}.md"));
        if atomic::create_if_missing(&path, contents.as_bytes())? {
            return Ok(path);
        }
    }
    unreachable!("the names never end")
}

fn short_name(text: &str) -> String {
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
    use std::fs;

    use time::macros::datetime;

    use super::*;

    const AT: OffsetDateTime = datetime!(2026-12-28 19:04:05 UTC);

    fn home() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(NOTES)).unwrap();
        home
    }

    fn yours<'a>(text: &'a str, repo: Option<&'a RepoId>) -> NewNote<'a> {
        NewNote {
            by: WrittenBy::You,
            repo,
            text,
        }
    }

    #[test]
    fn a_note_is_markdown_with_its_repo() {
        let home = home();
        let repo = RepoId("github.com/example/api".to_string());
        let note = yours("That a retry can save a write twice.", Some(&repo));
        let path = save(home.path(), &note, AT).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        assert_eq!(name, "2026-12-28-that-a-retry-can-save-a.md");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("---\nby: you\nat: "), "{text}");
        assert!(
            text.contains("repo: github.com/example/api\n---\n"),
            "{text}"
        );
        assert!(text.ends_with("\n\nThat a retry can save a write twice.\n"));
    }

    #[test]
    fn two_notes_with_the_same_words_are_two_files() {
        let home = home();
        let first = save(home.path(), &yours("The key.", None), AT).unwrap();
        let second = save(home.path(), &yours("The key.", None), AT).unwrap();
        assert_ne!(first, second);
        assert!(second.ends_with("2026-12-28-the-key-2.md"));
    }

    #[test]
    fn a_name_never_leaves_the_folder() {
        assert_eq!(short_name("../../.ssh/config"), "ssh-config");
        assert_eq!(short_name("???"), NO_WORDS);
        assert_eq!(short_name(&"a".repeat(500)).len(), MOST_LETTERS_IN_A_NAME);
        assert_eq!(short_name("Porquê é que falhou"), "porquê-é-que-falhou");
    }
}
