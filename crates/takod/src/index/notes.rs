pub mod filters;
pub mod list;

use std::path::Path;

use rusqlite::{Connection, params};
use tako_protocol::note::WrittenBy;
use tako_protocol::storage::FileError;

use crate::index::docs::{Doc, DocPlace};
use crate::index::store::StoreResult;
use crate::learner::concepts::Key;
use crate::notes::NoteFile;
use crate::notes::file::NoteFields;

pub const CODE: &str = "code";
pub const CONCEPT: &str = "concept";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteRow {
    name: Option<String>,
    session: Option<String>,
    first_words: String,
    code: Vec<String>,
    concepts: Vec<String>,
    error: Option<FileError>,
}

pub fn read(place: DocPlace, path: &Path, bytes: &[u8]) -> Doc {
    let NoteFile {
        title,
        first_words,
        searched_text,
        fields,
    } = NoteFile::of(path, bytes);
    let by = fields.as_ref().ok().map(|fields| fields.by);
    let (fields, error) = match fields {
        Ok(fields) => (fields, None),
        Err(error) => (NoteFields::default(), Some(error)),
    };
    Doc {
        place: DocPlace {
            repo: fields.repo.map(|repo| repo.0),
            ..place
        },
        title,
        body: searched_text,
        author: by.map(WrittenBy::as_str).map(str::to_string),
        created: fields.at,
        note: Some(NoteRow {
            name: fields.name,
            session: fields.session.map(|session| session.0),
            first_words,
            code: fields.code,
            concepts: fields.concepts,
            error,
        }),
    }
}

pub fn save(db: &Connection, doc_id: i64, note: &NoteRow) -> StoreResult<()> {
    db.execute("DELETE FROM notes WHERE doc_id = ?1", [doc_id])?;
    let error = note.error.as_ref();
    db.prepare_cached(
        "INSERT INTO notes (doc_id, name, session, first_words, error, error_line, error_column)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?
    .execute(params![
        doc_id,
        note.name,
        note.session,
        note.first_words,
        error.map(|error| &error.message),
        error.and_then(|error| error.line).and_then(as_integer),
        error.and_then(|error| error.column).and_then(as_integer),
    ])?;
    let code = note.code.iter().map(|path| (CODE, path, code_key(path)));
    let concepts = note
        .concepts
        .iter()
        .map(|name| (CONCEPT, name, concept_key(name)));
    let mut add_area = db.prepare_cached(
        "INSERT INTO note_areas (doc_id, kind, name, key) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (kind, name, key) in code.chain(concepts) {
        if !key.is_empty() {
            add_area.execute(params![doc_id, kind, name, key])?;
        }
    }
    Ok(())
}

pub fn code_key(path: &str) -> String {
    let parts: Vec<&str> = path
        .trim()
        .split('/')
        .filter(|part| !matches!(*part, "" | "."))
        .collect();
    parts.join("/")
}

fn concept_key(name: &str) -> String {
    Key::of(name).as_str().to_string()
}

fn as_count(rows: usize) -> u32 {
    u32::try_from(rows).unwrap_or(u32::MAX)
}

fn as_integer(number: u64) -> Option<i64> {
    i64::try_from(number).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_has_one_key_however_you_write_it() {
        for path in ["src/routes", "./src/routes/", " src//routes "] {
            assert_eq!(code_key(path), "src/routes");
        }
        assert_eq!(code_key("."), "");
    }
}
