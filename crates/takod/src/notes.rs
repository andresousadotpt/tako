use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tako_protocol::storage::RepoId;
use time::OffsetDateTime;

use crate::{numbered_file, timestamp};

const NOTES: &str = "notes";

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
    let name = format!("{}-{}", at.date(), numbered_file::name_from(note.text));
    numbered_file::create(&home.join(NOTES), &name, &contents)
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
}
