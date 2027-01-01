use std::path::{Component, Path};

use serde::Deserialize;
use tako_protocol::index::DocKind;

use crate::index::notes::NoteRow;
use crate::notes::NOTES;
use crate::yaml;

const MEMORY: &str = "memory";
const REPOS: &str = "repos";
const CORE_MEMORY_FILE: &str = "MEMORY.md";
pub const KNOWLEDGE_FILE: &str = "knowledge.md";
const FACTS: &str = "facts";
const EPISODES: &str = "episodes";
const MARKDOWN: &str = "md";

pub const DOC_FOLDERS: [&str; 3] = [NOTES, MEMORY, REPOS];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocPlace {
    pub kind: DocKind,
    pub bot: Option<String>,
    pub repo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    pub place: DocPlace,
    pub title: String,
    pub body: String,
    pub author: Option<String>,
    pub created: Option<String>,
    pub note: Option<NoteRow>,
}

#[derive(Debug, Default, Deserialize)]
struct DocFields {
    title: Option<String>,
    description: Option<String>,
    author: Option<String>,
    created: Option<serde_json::Value>,
}

pub fn is_in_doc_folder(relative: &Path) -> bool {
    relative.components().next().is_some_and(|first| {
        DOC_FOLDERS
            .iter()
            .any(|folder| first.as_os_str() == *folder)
    })
}

pub fn place(relative: &Path) -> Option<DocPlace> {
    if relative.extension()? != MARKDOWN {
        return None;
    }
    let parts = normal_parts(relative)?;
    match parts.first()?.as_str() {
        NOTES => note_place(&parts[1..]),
        MEMORY => memory_place(&parts[1..]),
        REPOS => knowledge_place(&parts[1..]),
        _ => None,
    }
}

fn normal_parts(path: &Path) -> Option<Vec<String>> {
    path.components()
        .map(|component| match component {
            Component::Normal(part) => part.to_str().map(str::to_string),
            _ => None,
        })
        .collect()
}

fn note_place(parts: &[String]) -> Option<DocPlace> {
    let is_hidden = parts.iter().any(|part| part.starts_with('.'));
    (!parts.is_empty() && !is_hidden).then_some(DocPlace {
        kind: DocKind::Note,
        bot: None,
        repo: None,
    })
}

fn memory_place(parts: &[String]) -> Option<DocPlace> {
    let (file, folders) = parts.split_last()?;
    let (kind, bot_index) = if file == CORE_MEMORY_FILE {
        (DocKind::Memory, folders.len().checked_sub(1)?)
    } else {
        let layer = folders.iter().rposition(|folder| is_layer(folder))?;
        (layer_kind(&folders[layer]), layer.checked_sub(1)?)
    };
    let repo = folders[..bot_index].join("/");
    Some(DocPlace {
        kind,
        bot: Some(folders[bot_index].clone()),
        repo: (!repo.is_empty()).then_some(repo),
    })
}

fn is_layer(folder: &str) -> bool {
    folder == FACTS || folder == EPISODES
}

fn layer_kind(folder: &str) -> DocKind {
    if folder == FACTS {
        DocKind::Fact
    } else {
        DocKind::Episode
    }
}

fn knowledge_place(parts: &[String]) -> Option<DocPlace> {
    let (file, repo) = parts.split_last()?;
    (file == KNOWLEDGE_FILE && !repo.is_empty()).then(|| DocPlace {
        kind: DocKind::Knowledge,
        bot: None,
        repo: Some(repo.join("/")),
    })
}

pub fn read(place: DocPlace, path: &Path, text: &str) -> Doc {
    let (fields, body) = match yaml::split_frontmatter(text) {
        Ok(split) => (frontmatter_fields(path, split.yaml), split.body),
        Err(_) => (DocFields::default(), text),
    };
    Doc {
        title: fields
            .title
            .or(fields.description)
            .or_else(|| first_heading(body))
            .unwrap_or_else(|| file_stem(path)),
        body: body.to_string(),
        author: fields.author,
        created: fields.created.as_ref().and_then(scalar_text),
        note: None,
        place,
    }
}

fn frontmatter_fields(path: &Path, yaml_text: Option<&str>) -> DocFields {
    yaml_text
        .and_then(|text| yaml::parse::<DocFields>(path, text).ok())
        .unwrap_or_default()
}

fn scalar_text(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn first_heading(body: &str) -> Option<String> {
    body.lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(|heading| heading.trim().to_string())
        .filter(|heading| !heading.is_empty())
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place_of(path: &str) -> Option<DocPlace> {
        place(Path::new(path))
    }

    fn expected(kind: DocKind, bot: Option<&str>, repo: Option<&str>) -> Option<DocPlace> {
        Some(DocPlace {
            kind,
            bot: bot.map(str::to_string),
            repo: repo.map(str::to_string),
        })
    }

    #[test]
    fn finds_notes() {
        assert_eq!(
            place_of("notes/oauth.md"),
            expected(DocKind::Note, None, None)
        );
        assert_eq!(
            place_of("notes/2026/retry.md"),
            expected(DocKind::Note, None, None)
        );
        for path in [
            "notes/picture.png",
            "notes/.trash/2026-12-29/a.md",
            "notes/.draft.md",
        ] {
            assert_eq!(place_of(path), None, "{path}");
        }
    }

    #[test]
    fn finds_a_global_bots_memory() {
        assert_eq!(
            place_of("memory/inbox/MEMORY.md"),
            expected(DocKind::Memory, Some("inbox"), None)
        );
        assert_eq!(
            place_of("memory/inbox/facts/emails.md"),
            expected(DocKind::Fact, Some("inbox"), None)
        );
        assert_eq!(
            place_of("memory/inbox/episodes/2026-12-15.md"),
            expected(DocKind::Episode, Some("inbox"), None)
        );
    }

    #[test]
    fn finds_a_repo_bots_memory() {
        assert_eq!(
            place_of("memory/gitlab.com/group/sub/api/triage/facts/labels.md"),
            expected(
                DocKind::Fact,
                Some("triage"),
                Some("gitlab.com/group/sub/api")
            )
        );
        assert_eq!(
            place_of("memory/github.com/acme/api/triage/MEMORY.md"),
            expected(DocKind::Memory, Some("triage"), Some("github.com/acme/api"))
        );
    }

    #[test]
    fn finds_business_knowledge() {
        assert_eq!(
            place_of("repos/github.com/acme/api/knowledge.md"),
            expected(DocKind::Knowledge, None, Some("github.com/acme/api"))
        );
        assert_eq!(place_of("repos/github.com/acme/api/settings.yaml"), None);
    }

    #[test]
    fn skips_other_files() {
        assert_eq!(place_of("settings.yaml"), None);
        assert_eq!(place_of("arms/reader.md"), None);
        assert_eq!(place_of("memory/MEMORY.md"), None);
        assert_eq!(place_of("memory/inbox/notes.md"), None);
    }

    #[test]
    fn knows_the_doc_folders() {
        assert!(is_in_doc_folder(Path::new("notes/sub")));
        assert!(is_in_doc_folder(Path::new("memory")));
        assert!(!is_in_doc_folder(Path::new("logs/takod.log")));
        assert!(!is_in_doc_folder(Path::new("cache/tako.db")));
    }

    #[test]
    fn reads_the_title_and_fields() {
        let path = "memory/inbox/facts/oauth.md";
        let text =
            "---\nauthor: inbox\ncreated: 2026-12-15\n---\n# OAuth refresh\n\nTokens expire.\n";
        let doc = read(place_of(path).unwrap(), Path::new(path), text);
        assert_eq!(doc.title, "OAuth refresh");
        assert_eq!(doc.author.as_deref(), Some("inbox"));
        assert_eq!(doc.created.as_deref(), Some("2026-12-15"));
        assert_eq!(doc.body, "# OAuth refresh\n\nTokens expire.\n");
    }

    #[test]
    fn a_fact_is_named_by_its_description() {
        let path = "memory/inbox/facts/emails.md";
        let text = "---\ndescription: Which emails need an answer\n---\n\nOnly some.\n";
        let doc = read(place_of(path).unwrap(), Path::new(path), text);
        assert_eq!(doc.title, "Which emails need an answer");
    }

    #[test]
    fn with_no_heading_the_title_is_the_file_name() {
        let path = "memory/inbox/facts/retry.md";
        let text = "Back off and try again.\n";
        let doc = read(place_of(path).unwrap(), Path::new(path), text);
        assert_eq!(doc.title, "retry");
    }
}
