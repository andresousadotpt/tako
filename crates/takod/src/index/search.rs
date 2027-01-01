use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use tako_protocol::bot::BotId;
use tako_protocol::index::{
    CodeHit, CodeSearchParams, DocHit, DocKind, DocsSearchParams, DocsSearchResult,
};
use tako_protocol::storage::RepoId;

use crate::index::code::{CodeFilter, CodeReader};
use crate::index::store::StoreError;
use crate::notes::id;

pub const DEFAULT_LIMIT: u32 = 20;
pub const MAX_LIMIT: u32 = 200;
pub const SNIPPET_START: &str = "**";
pub const SNIPPET_END: &str = "**";
pub const SNIPPET_TOKENS: i64 = 16;
pub const TITLE_WEIGHT: f64 = 5.0;
pub const BODY_WEIGHT: f64 = 1.0;

pub fn limit(asked: Option<u32>) -> u32 {
    asked.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}

pub fn fts_query(text: &str) -> Option<String> {
    let words: Vec<&str> = text
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let (last, rest) = words.split_last()?;
    let mut terms: Vec<String> = rest.iter().map(|word| format!("\"{word}\"")).collect();
    terms.push(format!("\"{last}\"*"));
    Some(terms.join(" "))
}

pub struct ArmDoc {
    pub hit: DocHit,
    pub text: String,
}

#[derive(Clone, Copy)]
enum Reader<'a> {
    Anyone,
    Arm { repos: &'a [RepoId] },
    OneBot,
}

struct Found {
    doc_id: i64,
    hit: DocHit,
}

pub fn search_docs(
    db: &Connection,
    params: &DocsSearchParams,
) -> Result<DocsSearchResult, StoreError> {
    let hits = find_docs(db, params, Reader::Anyone)?.into_iter();
    Ok(DocsSearchResult {
        hits: hits.map(|found| found.hit).collect(),
    })
}

pub fn search_docs_for_an_arm(
    db: &Connection,
    params: &DocsSearchParams,
    repos: &[RepoId],
) -> Result<Vec<ArmDoc>, StoreError> {
    let same_moment = db.unchecked_transaction()?;
    let mut text_of = same_moment.prepare_cached("SELECT body FROM docs WHERE id = ?1")?;
    let mut docs = Vec::new();
    for Found { doc_id, hit } in find_docs(&same_moment, params, Reader::Arm { repos })? {
        let text = text_of.query_row([doc_id], |row| row.get(0))?;
        docs.push(ArmDoc { hit, text });
    }
    Ok(docs)
}

pub fn search_docs_of_a_bot(
    db: &Connection,
    params: &DocsSearchParams,
    bot: &BotId,
) -> Result<Vec<DocHit>, StoreError> {
    let params = DocsSearchParams {
        bot: Some(bot.name.clone()),
        repo: bot.repo.clone(),
        ..params.clone()
    };
    let found = find_docs(db, &params, Reader::OneBot)?.into_iter();
    Ok(found.map(|found| found.hit).collect())
}

pub fn snippet_in(title: &str, text: &str, query: &str) -> rusqlite::Result<Option<String>> {
    let Some(query) = fts_query(query) else {
        return Ok(None);
    };
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE VIRTUAL TABLE one USING fts5(
             title, body, tokenize = 'unicode61 remove_diacritics 2'
         );",
    )?;
    db.execute("INSERT INTO one VALUES (?1, ?2)", [title, text])?;
    db.query_row(
        "SELECT snippet(one, 1, ?1, ?2, '…', ?3) FROM one WHERE one MATCH ?4",
        params![SNIPPET_START, SNIPPET_END, SNIPPET_TOKENS, query],
        |row| row.get(0),
    )
    .optional()
}

fn find_docs(
    db: &Connection,
    params: &DocsSearchParams,
    reader: Reader,
) -> Result<Vec<Found>, StoreError> {
    let Some(query) = fts_query(&params.query) else {
        return Ok(Vec::new());
    };
    let only_notes_of = match reader {
        Reader::Arm { repos } => Some(json!(repos).to_string()),
        Reader::Anyone | Reader::OneBot => None,
    };
    let only_this_bot = matches!(reader, Reader::OneBot);
    let kinds = kinds_json(&params.kinds);
    let mut statement = db.prepare_cached(
        "SELECT r.path, f.path, d.kind, d.title,
                snippet(docs_fts, 1, ?1, ?2, '…', ?3),
                d.bot, d.repo_id, d.author, d.created, d.id
         FROM docs_fts
         JOIN docs d ON d.id = docs_fts.rowid
         JOIN files f ON f.id = d.file_id
         JOIN roots r ON r.id = f.root_id
         LEFT JOIN notes n ON n.doc_id = d.id
         WHERE docs_fts MATCH ?4
           AND (?5 IS NULL OR d.kind IN (SELECT value FROM json_each(?5)))
           AND (?6 IS NULL OR d.bot = ?6)
           AND ((?7 IS NULL AND NOT ?15) OR d.repo_id IS ?7)
           AND (?8 IS NULL OR d.author = ?8)
           AND (?9 IS NULL OR d.created >= ?9)
           AND (?10 IS NULL OR d.created <= ?10)
           AND (?14 IS NULL OR d.kind <> 'note' OR (
                    n.doc_id IS NOT NULL AND n.error IS NULL
                    AND (d.repo_id IS NULL OR d.repo_id IN (SELECT value FROM json_each(?14)))
               ))
         ORDER BY bm25(docs_fts, ?11, ?12)
         LIMIT ?13",
    )?;
    let hits = statement
        .query_map(
            params![
                SNIPPET_START,
                SNIPPET_END,
                SNIPPET_TOKENS,
                query,
                kinds,
                params.bot,
                params.repo.as_ref().map(|repo| repo.0.as_str()),
                params.author,
                params.created_from,
                params.created_to,
                TITLE_WEIGHT,
                BODY_WEIGHT,
                limit(params.limit),
                only_notes_of,
                only_this_bot,
            ],
            |row| {
                let path_in_home: String = row.get(1)?;
                let kind = DocKind::from_name(&row.get::<_, String>(2)?).unwrap_or(DocKind::Note);
                let hit = DocHit {
                    path: PathBuf::from(row.get::<_, String>(0)?).join(&path_in_home),
                    kind,
                    note: (kind == DocKind::Note).then(|| id::of(&path_in_home)),
                    title: row.get(3)?,
                    snippet: row.get(4)?,
                    bot: row.get(5)?,
                    repo: row.get::<_, Option<String>>(6)?.map(RepoId),
                    author: row.get(7)?,
                    created: row.get(8)?,
                };
                let doc_id = row.get(9)?;
                Ok(Found { doc_id, hit })
            },
        )?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(hits)
}

fn kinds_json(kinds: &[DocKind]) -> Option<String> {
    if kinds.is_empty() {
        return None;
    }
    let names: Vec<&str> = kinds.iter().map(|kind| kind.as_str()).collect();
    serde_json::to_string(&names).ok()
}

pub fn search_code(
    db: &Connection,
    code: &CodeReader,
    params: &CodeSearchParams,
) -> Result<Vec<CodeHit>, StoreError> {
    let filter = CodeFilter {
        repo: params.repo.as_ref().map(|repo| repo.0.as_str()),
        lang: params.lang.as_deref(),
    };
    let limit = usize::try_from(limit(params.limit)).unwrap_or(usize::MAX);
    let chunk_ids = code.search(&params.query, &filter, limit)?;
    let mut hits = Vec::with_capacity(chunk_ids.len());
    for chunk_id in chunk_ids {
        if let Some(hit) = code_hit(db, &chunk_id)? {
            hits.push(hit);
        }
    }
    Ok(hits)
}

fn code_hit(db: &Connection, chunk_id: &str) -> Result<Option<CodeHit>, StoreError> {
    let Ok(id) = blake3::Hash::from_hex(chunk_id) else {
        return Ok(None);
    };
    let mut statement = db.prepare_cached(
        "SELECT r.path, f.path, c.start_line, c.end_line, c.symbol, c.lang, r.repo_id
         FROM chunks c
         JOIN files f ON f.id = c.file_id
         JOIN roots r ON r.id = f.root_id
         WHERE c.id = ?1",
    )?;
    let hit = statement
        .query_row([id.as_bytes().as_slice()], |row| {
            Ok(CodeHit {
                path: PathBuf::from(row.get::<_, String>(0)?).join(row.get::<_, String>(1)?),
                start_line: row.get(2)?,
                end_line: row.get(3)?,
                symbol: row.get(4)?,
                lang: row.get(5)?,
                repo: row.get::<_, Option<String>>(6)?.map(RepoId),
                line: None,
                text: None,
                by_meaning: false,
            })
        })
        .optional()?;
    Ok(hit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::database;

    #[test]
    fn quotes_each_word_and_matches_the_last_as_a_prefix() {
        assert_eq!(
            fts_query("oauth refr").as_deref(),
            Some("\"oauth\" \"refr\"*")
        );
    }

    #[test]
    fn drops_fts_syntax() {
        assert_eq!(
            fts_query("retry OR \"x\" -y*").as_deref(),
            Some("\"retry\" \"OR\" \"x\" \"y\"*")
        );
        assert_eq!(fts_query("  -- "), None);
    }

    #[test]
    fn one_text_is_searched_like_the_index() {
        let snippet = |query: &str| snippet_in("Café", "Refresh the tokens.", query).unwrap();
        assert_eq!(snippet("tok").as_deref(), Some("Refresh the **tokens**."));
        assert_eq!(snippet("cafe").as_deref(), Some("Refresh the tokens."));
        assert_eq!(snippet("missing"), None);
        assert_eq!(snippet("--"), None);
    }

    #[test]
    fn a_bot_finds_only_its_own_memory() {
        let mut db = Connection::open_in_memory().unwrap();
        database::migrations().to_latest(&mut db).unwrap();
        db.execute_batch(
            "INSERT INTO roots (id, path, kind, state) VALUES (1, '/home', 'home', 'ready');",
        )
        .unwrap();
        for (id, bot, repo) in [
            (1, "inbox", None),
            (2, "inbox", Some("github.com/acme/api")),
            (3, "triage", None),
        ] {
            db.execute(
                "INSERT INTO files (id, root_id, path, size, mtime_ns, hash) VALUES (?1, 1, ?2, 1, 1, x'00')",
                params![id, format!("{id}.md")],
            )
            .unwrap();
            db.execute(
                "INSERT INTO docs (file_id, kind, title, body, bot, repo_id) VALUES (?1, 'fact', 'Emails', 'newsletters', ?2, ?3)",
                params![id, bot, repo],
            )
            .unwrap();
        }
        let found = |repo: Option<&str>| {
            let bot = BotId {
                repo: repo.map(|id| RepoId(id.to_string())),
                name: "inbox".to_string(),
            };
            let params = DocsSearchParams {
                query: "newsletters".to_string(),
                ..DocsSearchParams::default()
            };
            let hits = search_docs_of_a_bot(&db, &params, &bot).unwrap();
            let paths = hits.iter().map(|hit| hit.path.display().to_string());
            paths.collect::<Vec<_>>()
        };
        assert_eq!(found(None), ["/home/1.md"]);
        assert_eq!(found(Some("github.com/acme/api")), ["/home/2.md"]);
        assert!(found(Some("github.com/acme/web")).is_empty());
    }

    #[test]
    fn the_limit_stays_in_range() {
        assert_eq!(limit(None), DEFAULT_LIMIT);
        assert_eq!(limit(Some(0)), 1);
        assert_eq!(limit(Some(10_000)), MAX_LIMIT);
    }
}
