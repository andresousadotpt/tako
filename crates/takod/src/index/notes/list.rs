use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Row, named_params, params};
use serde_json::json;
use tako_protocol::learner::Area;
use tako_protocol::note::{Note, NoteAbout, NoteListParams, NoteListResult, WrittenBy};
use tako_protocol::storage::{FileError, RepoId};
use tako_protocol::types::SessionId;
use time::OffsetDateTime;

use super::{CODE, CONCEPT, as_count, code_key};
use crate::index::search::{
    BODY_WEIGHT, SNIPPET_END, SNIPPET_START, SNIPPET_TOKENS, TITLE_WEIGHT, fts_query,
};
use crate::index::store::StoreResult;
use crate::learner::concepts::{Concepts, Key};
use crate::notes::id;
use crate::timestamp;

const DEFAULT_LIMIT: u32 = 100;
const MAX_LIMIT: u32 = 200;
const MATCH_START: char = '\u{2}';
const MATCH_END: char = '\u{3}';
const HEADING_MARKS: [char; 2] = ['#', ' '];

const FITS: &str = "
    (:by IS NULL OR d.author IS :by)
    AND (:repo IS NULL OR d.repo_id IS :repo)
    AND (NOT :no_repo OR (d.repo_id IS NULL AND n.error IS NULL))
    AND (:kind IS NULL OR (
        (:area_repo IS NULL OR d.repo_id IS :area_repo)
        AND EXISTS (
            SELECT 1 FROM note_areas a
            WHERE a.doc_id = n.doc_id AND a.kind = :kind AND (
                a.key IN (SELECT value FROM json_each(:keys))
                OR substr(a.key, 1, length(:folder)) = :folder
            )
        )
    ))";

#[derive(Default)]
struct AreaFilter {
    kind: Option<&'static str>,
    repo: Option<String>,
    keys: String,
    folder: Option<String>,
}

impl AreaFilter {
    fn of(area: &Area, concepts: &Concepts) -> AreaFilter {
        match area {
            Area::Code { repo, path } => {
                let key = code_key(path);
                AreaFilter {
                    kind: Some(CODE),
                    repo: Some(repo.0.clone()),
                    keys: json!([key]).to_string(),
                    folder: Some(if key.is_empty() {
                        String::new()
                    } else {
                        format!("{key}/")
                    }),
                }
            }
            Area::Concept { name } => {
                let keys = concepts.keys_of(name);
                let keys: Vec<&str> = keys.iter().map(Key::as_str).collect();
                AreaFilter {
                    kind: Some(CONCEPT),
                    keys: json!(keys).to_string(),
                    ..AreaFilter::default()
                }
            }
        }
    }
}

pub fn list(
    db: &Connection,
    params: &NoteListParams,
    concepts: &Concepts,
) -> StoreResult<NoteListResult> {
    let same_moment = db.unchecked_transaction()?;
    let words = fts_query(&params.query);
    let found = found_ids(&same_moment, params, words.as_deref(), concepts)?;
    let fitting: Vec<i64> = found
        .iter()
        .filter(|found| found.fits)
        .map(|found| found.doc_id)
        .collect();
    let limit = params.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let start = fitting.len().min(params.offset as usize);
    let end = fitting.len().min(start + limit as usize);
    let page = &fitting[start..end];
    let mut matching_words = match &words {
        Some(words) => matching_words_in_one_scan(&same_moment, page, words)?,
        None => HashMap::new(),
    };
    let mut notes = Vec::with_capacity(page.len());
    for doc_id in page {
        if let Some(mut note) = note(&same_moment, *doc_id)? {
            if let Some(matching) = matching_words.remove(doc_id) {
                note.first_words = matching;
            }
            notes.push(note);
        }
    }
    let total = match words {
        Some(_) => same_moment.query_row("SELECT count(*) FROM notes", [], |row| row.get(0))?,
        None => as_count(found.len()),
    };
    Ok(NoteListResult {
        notes,
        total,
        matches: as_count(fitting.len()),
        matches_without_filters: as_count(found.len()),
    })
}

pub fn get(db: &Connection, path_in_home: &str) -> StoreResult<Option<Note>> {
    let same_moment = db.unchecked_transaction()?;
    let doc_id = same_moment
        .query_row(
            "SELECT n.doc_id
             FROM notes n
             JOIN docs d ON d.id = n.doc_id
             JOIN files f ON f.id = d.file_id
             WHERE f.path = ?1",
            [path_in_home],
            |row| row.get(0),
        )
        .optional()?;
    match doc_id {
        Some(doc_id) => note(&same_moment, doc_id),
        None => Ok(None),
    }
}

struct FoundId {
    doc_id: i64,
    fits: bool,
}

fn found_ids(
    db: &Connection,
    params: &NoteListParams,
    words: Option<&str>,
    concepts: &Concepts,
) -> StoreResult<Vec<FoundId>> {
    let repo = match &params.about {
        Some(NoteAbout::Repo { repo }) => Some(&repo.0),
        Some(NoteAbout::NoRepo) | None => None,
    };
    let area = params.area.as_ref();
    let area = area.map_or_else(AreaFilter::default, |area| AreaFilter::of(area, concepts));
    let (from, matching, best_first) = match words {
        Some(_) => (
            "docs_fts JOIN notes n ON n.doc_id = docs_fts.rowid",
            "docs_fts MATCH :words",
            format!("bm25(docs_fts, {TITLE_WEIGHT}, {BODY_WEIGHT}),"),
        ),
        None => ("notes n", ":words IS NULL", String::new()),
    };
    let sql = format!(
        "SELECT n.doc_id, {FITS}
         FROM {from}
         JOIN docs d ON d.id = n.doc_id
         JOIN files f ON f.id = d.file_id
         WHERE {matching}
         ORDER BY {best_first} f.mtime_ns DESC, f.path"
    );
    let found = db
        .prepare_cached(&sql)?
        .query_map(
            named_params! {
                ":by": params.by.map(WrittenBy::as_str),
                ":repo": repo,
                ":no_repo": params.about == Some(NoteAbout::NoRepo),
                ":kind": area.kind,
                ":area_repo": area.repo,
                ":keys": area.keys,
                ":folder": area.folder,
                ":words": words,
            },
            |row| {
                Ok(FoundId {
                    doc_id: row.get(0)?,
                    fits: row.get(1)?,
                })
            },
        )?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(found)
}

fn note(db: &Connection, doc_id: i64) -> StoreResult<Option<Note>> {
    let row = db
        .prepare_cached(
            "SELECT r.path, f.path, d.title, n.first_words, d.author, n.name, d.repo_id,
                    n.session, f.mtime_ns, n.error, n.error_line, n.error_column
             FROM notes n
             JOIN docs d ON d.id = n.doc_id
             JOIN files f ON f.id = d.file_id
             JOIN roots r ON r.id = f.root_id
             WHERE n.doc_id = ?1",
        )?
        .query_row([doc_id], note_of)
        .optional()?;
    let Some(mut note) = row else {
        return Ok(None);
    };
    note.code = areas(db, doc_id, CODE)?;
    note.concepts = areas(db, doc_id, CONCEPT)?;
    Ok(Some(note))
}

fn note_of(row: &Row) -> rusqlite::Result<Note> {
    let home: String = row.get(0)?;
    let path_in_home: String = row.get(1)?;
    let path = Path::new(&home).join(&path_in_home);
    let by: Option<String> = row.get(4)?;
    let error: Option<String> = row.get(9)?;
    Ok(Note {
        note: id::of(&path_in_home),
        title: row.get(2)?,
        first_words: row.get(3)?,
        by: by.as_deref().and_then(WrittenBy::from_name),
        name: row.get(5)?,
        repo: row.get::<_, Option<String>>(6)?.map(RepoId),
        code: Vec::new(),
        concepts: Vec::new(),
        session: row.get::<_, Option<String>>(7)?.map(SessionId),
        changed_at: time_text(row.get(8)?),
        error: error_of(&path, error, row.get(10)?, row.get(11)?),
        path,
    })
}

fn error_of(
    path: &Path,
    message: Option<String>,
    line: Option<i64>,
    column: Option<i64>,
) -> Option<FileError> {
    let as_place = |number: Option<i64>| number.and_then(|number| u64::try_from(number).ok());
    Some(FileError {
        path: PathBuf::from(path),
        line: as_place(line),
        column: as_place(column),
        message: message?,
    })
}

fn time_text(mtime_ns: i64) -> String {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(mtime_ns))
        .and_then(|time| time.replace_nanosecond(0))
        .map(timestamp::of)
        .unwrap_or_default()
}

fn areas(db: &Connection, doc_id: i64, kind: &str) -> StoreResult<Vec<String>> {
    let names = db
        .prepare_cached("SELECT name FROM note_areas WHERE doc_id = ?1 AND kind = ?2 ORDER BY id")?
        .query_map(params![doc_id, kind], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(names)
}

fn matching_words_in_one_scan(
    db: &Connection,
    page: &[i64],
    words: &str,
) -> StoreResult<HashMap<i64, String>> {
    let snippets: Vec<(i64, String)> = db
        .prepare_cached(
            "SELECT rowid, snippet(docs_fts, 1, ?1, ?2, '…', ?3)
             FROM docs_fts
             WHERE docs_fts MATCH ?4 AND +rowid IN (SELECT value FROM json_each(?5))",
        )?
        .query_map(
            params![
                MATCH_START.to_string(),
                MATCH_END.to_string(),
                SNIPPET_TOKENS,
                words,
                json!(page).to_string(),
            ],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?
        .collect::<Result<_, _>>()?;
    let matching = snippets
        .into_iter()
        .filter(|(_, snippet)| snippet.contains(MATCH_START));
    Ok(matching
        .map(|(doc_id, snippet)| (doc_id, on_one_line(&snippet)))
        .collect())
}

fn on_one_line(snippet: &str) -> String {
    let words: Vec<&str> = snippet.split_whitespace().collect();
    words
        .join(" ")
        .trim_start_matches(HEADING_MARKS)
        .replace(MATCH_START, SNIPPET_START)
        .replace(MATCH_END, SNIPPET_END)
}
