use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::note::WrittenBy;
use tako_protocol::storage::{FileError, RepoId};
use tako_protocol::types::SessionId;
use time::OffsetDateTime;
use time::macros::format_description;

use super::{NOTES, title};
use crate::definitions::fields::Fields;
use crate::yaml::{file_error, split_frontmatter};
use crate::{numbered_file, timestamp};

pub const MAX_NOTE_BYTES: usize = 1024 * 1024;

const TOO_BIG: &str = "The file is over 1 MiB.";
const NOT_TEXT: &str = "The file isn't UTF-8 text.";
const NO_TIME: &str = "\"at\" isn't a time. Write it like 2026-12-28T19:04:05Z.";
const NO_REPO: &str = "\"repo\" is empty. Write a repo, like github.com/example/api, or remove it.";

#[derive(Debug, Serialize)]
struct Head<'a> {
    by: WrittenBy,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    repo: Option<&'a RepoId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session: Option<&'a SessionId>,
}

#[derive(Debug)]
pub struct NewNote<'a> {
    pub by: WrittenBy,
    pub name: Option<&'a str>,
    pub repo: Option<&'a RepoId>,
    pub session: Option<&'a SessionId>,
    pub text: &'a str,
}

pub fn save(home: &Path, note: &NewNote, at: OffsetDateTime) -> io::Result<PathBuf> {
    save_as(home, &numbered_file::name_from(note.text), note, at)
}

pub fn save_as(
    home: &Path,
    words: &str,
    note: &NewNote,
    at: OffsetDateTime,
) -> io::Result<PathBuf> {
    let head = Head {
        by: note.by,
        name: note.name,
        at: timestamp::of(at.replace_nanosecond(0).map_err(io::Error::other)?),
        repo: note.repo,
        session: note.session,
    };
    let head = serde_saphyr::to_string(&head).map_err(io::Error::other)?;
    let contents = format!("---\n{head}---\n\n{}\n", note.text.trim());
    let name = format!("{}-{words}", at.date());
    numbered_file::create(&home.join(NOTES), &name, &contents)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoteFields {
    pub by: WrittenBy,
    pub name: Option<String>,
    pub at: Option<String>,
    pub repo: Option<RepoId>,
    pub code: Vec<String>,
    pub concepts: Vec<String>,
    pub session: Option<SessionId>,
}

#[derive(Debug, Default, Deserialize)]
struct WrittenFields {
    by: Option<WrittenBy>,
    name: Option<String>,
    at: Option<String>,
    repo: Option<RepoId>,
    code: Option<Vec<String>>,
    concepts: Option<Vec<String>>,
    session: Option<SessionId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteFile {
    pub title: String,
    pub first_words: String,
    pub searched_text: String,
    pub fields: Result<NoteFields, FileError>,
}

pub fn first_bytes(path: &Path) -> io::Result<Vec<u8>> {
    let one_too_many = MAX_NOTE_BYTES as u64 + 1;
    let mut bytes = Vec::new();
    File::open(path)?
        .take(one_too_many)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn text_of<'a>(path: &Path, bytes: &'a [u8]) -> Result<&'a str, FileError> {
    if bytes.len() > MAX_NOTE_BYTES {
        return Err(file_error(path, TOO_BIG));
    }
    std::str::from_utf8(bytes).map_err(|_| file_error(path, NOT_TEXT))
}

impl NoteFile {
    pub fn of(path: &Path, bytes: &[u8]) -> NoteFile {
        match text_of(path, bytes) {
            Ok(text) => NoteFile::of_text(path, text),
            Err(error) => NoteFile {
                title: name_of(path),
                first_words: String::new(),
                searched_text: String::new(),
                fields: Err(error),
            },
        }
    }

    fn of_text(path: &Path, text: &str) -> NoteFile {
        let (yours, fields) = match split_frontmatter(text) {
            Ok(split) => (split.body, fields_of(path, split.yaml)),
            Err(error) => (
                without_its_first_line(text),
                Err(file_error(path, error.to_string())),
            ),
        };
        let titled = title::of(yours);
        NoteFile {
            first_words: titled
                .as_ref()
                .map(|own| own.first_words.clone())
                .unwrap_or_default(),
            title: titled.map_or_else(|| name_of(path), |own| own.title),
            searched_text: if fields.is_ok() { yours } else { text }.to_string(),
            fields,
        }
    }
}

fn without_its_first_line(text: &str) -> &str {
    text.split_once('\n').map_or("", |(_, rest)| rest)
}

fn fields_of(path: &Path, yaml: Option<&str>) -> Result<NoteFields, FileError> {
    let Some(yaml) = yaml else {
        return Ok(NoteFields::default());
    };
    let written: Option<WrittenFields> = Fields::of_frontmatter(path, yaml).parse()?;
    let written = written.unwrap_or_default();
    if written
        .repo
        .as_ref()
        .is_some_and(|repo| repo.0.trim().is_empty())
    {
        return Err(file_error(path, NO_REPO));
    }
    let at = written.at.as_deref().map(|at| {
        let time = timestamp::in_utc(at).or_else(|| is_a_day(at).then(|| at.to_string()));
        time.ok_or_else(|| file_error(path, NO_TIME))
    });
    Ok(NoteFields {
        by: written.by.unwrap_or_default(),
        name: written.name,
        at: at.transpose()?,
        repo: written.repo,
        code: written.code.unwrap_or_default(),
        concepts: written.concepts.unwrap_or_default(),
        session: written.session,
    })
}

fn is_a_day(text: &str) -> bool {
    time::Date::parse(text, format_description!("[year]-[month]-[day]")).is_ok()
}

pub fn name_of(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use time::macros::datetime;

    use super::*;

    const AT: OffsetDateTime = datetime!(2026-12-28 19:04:05.678 UTC);
    const EVERY_FIELD: &str = "---
by: bot
name: PR watcher
at: 2026-12-28T20:04:05+01:00
repo: github.com/example/sync-service
code:
    - src/routes/sync.ts
concepts:
    - idempotency
session: add-retry
mood: happy
---

# Idempotency keys

A retry sends the same write again.
";

    fn home() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(NOTES)).unwrap();
        home
    }

    fn yours<'a>(text: &'a str, repo: Option<&'a RepoId>) -> NewNote<'a> {
        NewNote {
            by: WrittenBy::You,
            name: None,
            repo,
            session: None,
            text,
        }
    }

    fn read(text: &str) -> NoteFile {
        NoteFile::of(Path::new("notes/2026-12-28-keys.md"), text.as_bytes())
    }

    fn why_broken(text: &str) -> FileError {
        read(text).fields.unwrap_err()
    }

    #[test]
    fn a_new_note_has_its_fields_and_reads_back() {
        let home = home();
        let repo = RepoId("github.com/example/api".to_string());
        let session = SessionId("add-retry".to_string());
        let note = NewNote {
            session: Some(&session),
            ..yours("That a retry can save a write twice.", Some(&repo))
        };
        let path = save(home.path(), &note, AT).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        assert_eq!(name, "2026-12-28-that-a-retry-can-save-a.md");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "---\nby: you\nat: \"2026-12-28T19:04:05Z\"\nrepo: github.com/example/api\nsession: add-retry\n---\n\nThat a retry can save a write twice.\n"
        );
        let fields = NoteFile::of(&path, &fs::read(&path).unwrap())
            .fields
            .unwrap();
        assert_eq!(fields.repo, Some(repo));
        assert_eq!(fields.session, Some(session));
        assert_eq!(fields.at.as_deref(), Some("2026-12-28T19:04:05Z"));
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
    fn reads_each_field_and_leaves_the_ones_it_doesnt_know() {
        let note = read(EVERY_FIELD);
        assert_eq!(note.title, "Idempotency keys");
        assert_eq!(note.first_words, "A retry sends the same write again.");
        assert!(note.searched_text.starts_with("\n# Idempotency"));
        assert_eq!(
            note.fields.unwrap(),
            NoteFields {
                by: WrittenBy::Bot,
                name: Some("PR watcher".to_string()),
                at: Some("2026-12-28T19:04:05Z".to_string()),
                repo: Some(RepoId("github.com/example/sync-service".to_string())),
                code: vec!["src/routes/sync.ts".to_string()],
                concepts: vec!["idempotency".to_string()],
                session: Some(SessionId("add-retry".to_string())),
            }
        );
    }

    #[test]
    fn a_note_with_no_fields_is_yours() {
        for text in [
            "Only text.\n",
            "---\n---\nOnly text.\n",
            "---\n# nothing here\n---\nOnly text.\n",
            "---\nby:\nrepo:\ncode:\n---\nOnly text.\n",
        ] {
            let note = read(text);
            assert_eq!(note.fields, Ok(NoteFields::default()), "{text}");
            assert_eq!(note.title, "Only text.");
        }
    }

    #[test]
    fn a_note_with_no_text_has_the_name_of_its_file() {
        assert_eq!(read("---\nby: you\n---\n").title, "2026-12-28-keys");
    }

    #[test]
    fn broken_fields_say_where_and_the_whole_file_is_searched() {
        let text = "---\nby: you\nrepo: [a,\n---\n\n# Keys\n\nMore.\n";
        let note = read(text);
        assert_eq!(
            (note.title.as_str(), note.first_words.as_str()),
            ("Keys", "More.")
        );
        assert_eq!(note.searched_text, text);
        let error = note.fields.unwrap_err();
        assert!(error.line.is_some_and(|line| line >= 3), "{error:?}");
        assert!(error.column.is_some());
        let error = why_broken("---\nby: you\nrepo: { a: 1 }\n---\nText\n");
        assert_eq!(error.line, Some(3), "{error:?}");
    }

    #[test]
    fn a_field_with_a_wrong_value_is_broken() {
        for text in [
            "---\nby: somebody\n---\nText\n",
            "---\nat: yesterday\n---\nText\n",
            "---\nrepo: \"\"\n---\nText\n",
            "---\ncode: src/lib.rs\n---\nText\n",
            "---\njust a line\n---\nText\n",
        ] {
            let error = why_broken(text);
            assert!(!error.message.is_empty(), "{text}");
        }
    }

    #[test]
    fn a_missing_second_marker_breaks_the_fields() {
        let text = "---\nby: you\n\n# Keys\n";
        let note = read(text);
        assert_eq!(note.title, "Keys");
        assert_eq!(note.searched_text, text);
        assert!(note.fields.unwrap_err().message.contains("no closing ---"));
    }

    #[test]
    fn a_day_with_no_time_is_enough() {
        let fields = read("---\nat: 2026-12-28\n---\nText\n").fields.unwrap();
        assert_eq!(fields.at.as_deref(), Some("2026-12-28"));
    }

    #[test]
    fn a_file_that_is_too_big_or_no_text_has_only_its_name() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("big.md");
        for (contents, why) in [
            (vec![b'a'; MAX_NOTE_BYTES + 100], TOO_BIG),
            (b"caf\xe9".to_vec(), NOT_TEXT),
        ] {
            fs::write(&path, contents).unwrap();
            let bytes = first_bytes(&path).unwrap();
            assert!(bytes.len() <= MAX_NOTE_BYTES + 1);
            let note = NoteFile::of(&path, &bytes);
            assert_eq!(
                (note.title.as_str(), note.searched_text.as_str()),
                ("big", "")
            );
            assert_eq!(note.fields.unwrap_err().message, why);
        }
        fs::write(&path, vec![b'a'; MAX_NOTE_BYTES]).unwrap();
        let bytes = first_bytes(&path).unwrap();
        assert!(NoteFile::of(&path, &bytes).fields.is_ok());
    }
}
