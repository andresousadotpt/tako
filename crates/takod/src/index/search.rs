use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, params};
use tako_protocol::index::{
    CodeHit, CodeSearchParams, DocHit, DocKind, DocsSearchParams, DocsSearchResult,
};
use tako_protocol::storage::RepoId;

use crate::index::code::{CodeFilter, CodeReader};
use crate::index::store::StoreError;

pub const DEFAULT_LIMIT: u32 = 20;
pub const MAX_LIMIT: u32 = 200;
pub const SNIPPET_START: &str = "**";
pub const SNIPPET_END: &str = "**";
const SNIPPET_TOKENS: i64 = 16;
const TITLE_WEIGHT: f64 = 5.0;
const BODY_WEIGHT: f64 = 1.0;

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

pub fn search_docs(
    db: &Connection,
    params: &DocsSearchParams,
) -> Result<DocsSearchResult, StoreError> {
    let Some(query) = fts_query(&params.query) else {
        return Ok(DocsSearchResult::default());
    };
    let kinds = kinds_json(&params.kinds);
    let mut statement = db.prepare_cached(
        "SELECT r.path, f.path, d.kind, d.title,
                snippet(docs_fts, 1, ?1, ?2, '…', ?3),
                d.bot, d.repo_id, d.author, d.created
         FROM docs_fts
         JOIN docs d ON d.id = docs_fts.rowid
         JOIN files f ON f.id = d.file_id
         JOIN roots r ON r.id = f.root_id
         WHERE docs_fts MATCH ?4
           AND (?5 IS NULL OR d.kind IN (SELECT value FROM json_each(?5)))
           AND (?6 IS NULL OR d.bot = ?6)
           AND (?7 IS NULL OR d.repo_id = ?7)
           AND (?8 IS NULL OR d.author = ?8)
           AND (?9 IS NULL OR d.created >= ?9)
           AND (?10 IS NULL OR d.created <= ?10)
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
            ],
            |row| {
                Ok(DocHit {
                    path: PathBuf::from(row.get::<_, String>(0)?).join(row.get::<_, String>(1)?),
                    kind: DocKind::from_name(&row.get::<_, String>(2)?).unwrap_or(DocKind::Note),
                    title: row.get(3)?,
                    snippet: row.get(4)?,
                    bot: row.get(5)?,
                    repo: row.get::<_, Option<String>>(6)?.map(RepoId),
                    author: row.get(7)?,
                    created: row.get(8)?,
                })
            },
        )?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(DocsSearchResult { hits })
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
    fn the_limit_stays_in_range() {
        assert_eq!(limit(None), DEFAULT_LIMIT);
        assert_eq!(limit(Some(0)), 1);
        assert_eq!(limit(Some(10_000)), MAX_LIMIT);
    }
}
