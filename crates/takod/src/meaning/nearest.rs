use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
use tako_protocol::index::{CodeHit, CodeSearchParams};
use tako_protocol::storage::RepoId;

use crate::meaning::vectors::MODEL;

pub const MOST_FILES: usize = 5;
const BEST_FILES_BY_WORDS: usize = 5;
pub const LEAST_ALIKE: f32 = 0.35;

pub fn find(
    db: &Connection,
    query: &[i8],
    roots: &[PathBuf],
    params: &CodeSearchParams,
    by_words: &[CodeHit],
) -> rusqlite::Result<Vec<CodeHit>> {
    let known = best_files(by_words);
    let roots: Vec<_> = roots.iter().map(|root| root.to_string_lossy()).collect();
    let roots = serde_json::json!(roots).to_string();
    let mut statement = db.prepare(
        "SELECT v.vector, r.path, f.path, c.start_line, c.end_line, c.symbol, c.lang, r.repo_id
         FROM roots r
         JOIN files f ON f.root_id = r.id
         JOIN chunks c ON c.file_id = f.id
         JOIN meaning.vectors v ON v.chunk_id = c.id AND v.model = ?1
         WHERE r.path IN (SELECT value FROM json_each(?2))
           AND (?3 IS NULL OR r.repo_id = ?3)
           AND (?4 IS NULL OR c.lang = ?4)",
    )?;
    let repo = params.repo.as_ref().map(|repo| repo.0.as_str());
    let mut rows = statement.query(params![MODEL, roots, repo, params.lang])?;
    let mut best: HashMap<PathBuf, (f32, CodeHit)> = HashMap::new();
    while let Some(row) = rows.next()? {
        let alike = alike(query, row.get_ref(0)?.as_blob()?);
        if alike < LEAST_ALIKE {
            continue;
        }
        let path = PathBuf::from(row.get::<_, String>(1)?).join(row.get::<_, String>(2)?);
        let is_better = best.get(&path).is_none_or(|(found, _)| alike > *found);
        if !is_better || known.contains(path.as_path()) {
            continue;
        }
        let hit = CodeHit {
            path: path.clone(),
            start_line: row.get(3)?,
            end_line: row.get(4)?,
            symbol: row.get(5)?,
            lang: row.get(6)?,
            repo: row.get::<_, Option<String>>(7)?.map(RepoId),
            line: None,
            text: None,
            by_meaning: true,
        };
        best.insert(path, (alike, hit));
    }
    let mut best: Vec<(f32, CodeHit)> = best.into_values().collect();
    best.sort_by(|one, other| {
        other
            .0
            .total_cmp(&one.0)
            .then_with(|| one.1.path.cmp(&other.1.path))
    });
    best.truncate(MOST_FILES);
    Ok(best.into_iter().map(|(_, hit)| hit).collect())
}

fn best_files(hits: &[CodeHit]) -> HashSet<&Path> {
    let mut files = HashSet::new();
    for hit in hits {
        if files.len() == BEST_FILES_BY_WORDS {
            break;
        }
        files.insert(hit.path.as_path());
    }
    files
}

pub fn alike(query: &[i8], vector: &[u8]) -> f32 {
    if query.len() != vector.len() {
        return 0.0;
    }
    let mut product = 0_i32;
    let mut query_length = 0_i32;
    let mut vector_length = 0_i32;
    for (one, other) in query.iter().zip(vector) {
        let one = i32::from(*one);
        let other = i32::from(i8::from_ne_bytes([*other]));
        product += one * other;
        query_length += one * one;
        vector_length += other * other;
    }
    if query_length == 0 || vector_length == 0 {
        return 0.0;
    }
    product as f32 / ((query_length as f32).sqrt() * (vector_length as f32).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_direction_is_most_alike() {
        let bytes = |vector: [i8; 3]| vector.map(|value| value.to_ne_bytes()[0]);
        assert!((alike(&[100, -50, 0], &bytes([50, -25, 0])) - 1.0).abs() < 0.001);
        assert!((alike(&[100, -50, 0], &bytes([-50, 25, 0])) + 1.0).abs() < 0.001);
        assert_eq!(alike(&[0, 0, 100], &bytes([50, -25, 0])), 0.0);
    }

    #[test]
    fn a_vector_of_another_model_is_not_alike() {
        assert_eq!(alike(&[1, 2, 3], &[1, 2]), 0.0);
        assert_eq!(alike(&[0, 0], &[1, 2]), 0.0);
    }
}
