use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{Connection, params};
use tako_protocol::learner::Area;
use tako_protocol::note::{AreaWithNotes, NoteListFiltersResult, RepoWithNotes, WrittenBy};
use tako_protocol::storage::RepoId;

use super::{CODE, CONCEPT, as_count};
use crate::index::store::StoreResult;
use crate::learner::concepts::Concepts;

struct CodeLink {
    doc_id: i64,
    repo: String,
    path: String,
}

struct ConceptLink {
    doc_id: i64,
    name: String,
    key: String,
}

pub fn list(db: &Connection, concepts: &Concepts) -> StoreResult<NoteListFiltersResult> {
    let same_moment = db.unchecked_transaction()?;
    Ok(NoteListFiltersResult {
        repos: repos(&same_moment)?,
        no_repo: notes_about_no_repo(&same_moment)?,
        areas: areas(&same_moment, concepts, None)?,
    })
}

pub fn areas_with_your_notes(db: &Connection, concepts: &Concepts) -> StoreResult<Vec<Area>> {
    let areas = areas(db, concepts, Some(WrittenBy::You))?;
    Ok(areas.into_iter().map(|own| own.area).collect())
}

fn areas(
    db: &Connection,
    concepts: &Concepts,
    by: Option<WrittenBy>,
) -> StoreResult<Vec<AreaWithNotes>> {
    let mut areas = code_areas(&code_links(db, by)?);
    areas.extend(concept_areas(concept_links(db, by)?, concepts));
    Ok(areas)
}

fn repos(db: &Connection) -> StoreResult<Vec<RepoWithNotes>> {
    let repos = db
        .prepare_cached(
            "SELECT d.repo_id, count(*)
             FROM notes n JOIN docs d ON d.id = n.doc_id
             WHERE d.repo_id IS NOT NULL
             GROUP BY d.repo_id ORDER BY d.repo_id",
        )?
        .query_map([], |row| {
            Ok(RepoWithNotes {
                repo: RepoId(row.get(0)?),
                notes: row.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(repos)
}

fn notes_about_no_repo(db: &Connection) -> StoreResult<u32> {
    let notes = db
        .prepare_cached(
            "SELECT count(*)
             FROM notes n JOIN docs d ON d.id = n.doc_id
             WHERE d.repo_id IS NULL AND n.error IS NULL",
        )?
        .query_row([], |row| row.get(0))?;
    Ok(notes)
}

fn code_links(db: &Connection, by: Option<WrittenBy>) -> StoreResult<Vec<CodeLink>> {
    let links = db
        .prepare_cached(
            "SELECT a.doc_id, d.repo_id, a.key
             FROM note_areas a JOIN docs d ON d.id = a.doc_id
             WHERE a.kind = ?1 AND d.repo_id IS NOT NULL AND (?2 IS NULL OR d.author IS ?2)",
        )?
        .query_map(params![CODE, by.map(WrittenBy::as_str)], |row| {
            Ok(CodeLink {
                doc_id: row.get(0)?,
                repo: row.get(1)?,
                path: row.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(links)
}

fn concept_links(db: &Connection, by: Option<WrittenBy>) -> StoreResult<Vec<ConceptLink>> {
    let links = db
        .prepare_cached(
            "SELECT a.doc_id, a.name, a.key
             FROM note_areas a JOIN docs d ON d.id = a.doc_id
             WHERE a.kind = ?1 AND (?2 IS NULL OR d.author IS ?2)
             ORDER BY a.id",
        )?
        .query_map(params![CONCEPT, by.map(WrittenBy::as_str)], |row| {
            Ok(ConceptLink {
                doc_id: row.get(0)?,
                name: row.get(1)?,
                key: row.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(links)
}

fn code_areas(links: &[CodeLink]) -> Vec<AreaWithNotes> {
    let mut notes: BTreeMap<(&str, &str), HashSet<i64>> = links
        .iter()
        .map(|link| ((link.repo.as_str(), link.path.as_str()), HashSet::new()))
        .collect();
    for link in links {
        for place in with_its_folders(&link.path) {
            if let Some(notes) = notes.get_mut(&(link.repo.as_str(), place)) {
                notes.insert(link.doc_id);
            }
        }
    }
    let areas = notes.into_iter().map(|((repo, path), notes)| {
        let area = Area::Code {
            repo: RepoId(repo.to_string()),
            path: path.to_string(),
        };
        with_count(area, &notes)
    });
    areas.collect()
}

fn with_its_folders(path: &str) -> impl Iterator<Item = &str> {
    let folders = path.match_indices('/').map(|(end, _)| &path[..end]);
    folders.chain([path])
}

fn concept_areas(links: Vec<ConceptLink>, concepts: &Concepts) -> Vec<AreaWithNotes> {
    let mut names: HashMap<String, String> = HashMap::new();
    let mut notes: HashMap<String, HashSet<i64>> = HashMap::new();
    for ConceptLink { doc_id, name, key } in links {
        let shown = names
            .entry(key)
            .or_insert_with(|| known_name(concepts, name));
        notes.entry(shown.clone()).or_default().insert(doc_id);
    }
    let mut notes: Vec<(String, HashSet<i64>)> = notes.into_iter().collect();
    notes.sort_by_cached_key(|(name, _)| (name.to_lowercase(), name.clone()));
    let areas = notes
        .into_iter()
        .map(|(name, notes)| with_count(Area::Concept { name }, &notes));
    areas.collect()
}

fn known_name(concepts: &Concepts, name: String) -> String {
    concepts
        .find(&name)
        .map_or(name, |concept| concept.name.clone())
}

fn with_count(area: Area, notes: &HashSet<i64>) -> AreaWithNotes {
    AreaWithNotes {
        area,
        notes: as_count(notes.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learner::concepts::Concept;

    fn code(doc_id: i64, repo: &str, path: &str) -> CodeLink {
        CodeLink {
            doc_id,
            repo: repo.to_string(),
            path: path.to_string(),
        }
    }

    fn concept(doc_id: i64, name: &str, key: &str) -> ConceptLink {
        ConceptLink {
            doc_id,
            name: name.to_string(),
            key: key.to_string(),
        }
    }

    fn shown(areas: Vec<AreaWithNotes>) -> Vec<(String, u32)> {
        let name = |area| match area {
            Area::Code { repo, path } => format!("{}:{path}", repo.0),
            Area::Concept { name } => name,
        };
        let shown = areas.into_iter().map(|own| (name(own.area), own.notes));
        shown.collect()
    }

    #[test]
    fn a_folder_counts_each_note_in_it_once() {
        let links = [
            code(1, "api", "src/sync.ts"),
            code(1, "api", "src"),
            code(2, "api", "src/sync.ts"),
            code(3, "api", "src-old/sync.ts"),
            code(4, "web", "src"),
        ];
        let expected = [
            ("api:src", 2),
            ("api:src-old/sync.ts", 1),
            ("api:src/sync.ts", 2),
            ("web:src", 1),
        ];
        let expected = expected.map(|(name, notes)| (name.to_string(), notes));
        assert_eq!(shown(code_areas(&links)), expected);
    }

    #[test]
    fn a_concept_and_its_other_names_are_one_area() {
        let concepts = Concepts {
            concepts: vec![Concept {
                name: "OAuth".to_string(),
                about: String::new(),
                other_names: vec!["login flow".to_string()],
            }],
        };
        let links = vec![
            concept(1, "o-auth", "oauth"),
            concept(1, "login flow", "loginflow"),
            concept(2, "Login Flow", "loginflow"),
            concept(3, "Idempotency", "idempotency"),
            concept(4, "idempotency", "idempotency"),
        ];
        let expected = [("Idempotency", 2), ("OAuth", 2)];
        let expected = expected.map(|(name, notes)| (name.to_string(), notes));
        assert_eq!(shown(concept_areas(links, &concepts)), expected);
    }
}
