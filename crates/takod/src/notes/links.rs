use std::path::Path;
use std::{fmt, io};

use serde_json::{Value, json};
use tako_protocol::note::{CodeToLink, NoteId, NoteLinks};
use tako_protocol::storage::RepoId;

use super::file::{NoteFile, text_of};
use super::place::{self, Missing};
use super::{id, row};
use crate::learner::concepts::Concepts;
use crate::settings::{EditError, set_value};
use crate::yaml::split_frontmatter;

const MOST_PLACES: usize = 12;
const MOST_CONCEPTS: usize = 8;
const MARKER: &str = "---";

#[derive(Debug)]
pub enum CantLink {
    NoNote,
    WrongLinks,
    FileChanged,
    BrokenFields(String),
    Failed(String),
}

impl fmt::Display for CantLink {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CantLink::NoNote => formatter.write_str("the note is gone"),
            CantLink::WrongLinks => formatter.write_str("the link isn't in the note's repo"),
            CantLink::FileChanged => formatter.write_str("the file changed"),
            CantLink::BrokenFields(why) | CantLink::Failed(why) => formatter.write_str(why),
        }
    }
}

impl From<io::Error> for CantLink {
    fn from(error: io::Error) -> CantLink {
        match error.kind() {
            io::ErrorKind::NotFound => CantLink::NoNote,
            _ => CantLink::Failed(error.to_string()),
        }
    }
}

pub fn set(home: &Path, note: &NoteId, version: &str, links: &NoteLinks) -> Result<(), CantLink> {
    if !are_right(links) {
        return Err(CantLink::WrongLinks);
    }
    let path_in_home = id::path_in_home(note).ok_or(CantLink::NoNote)?;
    let path = home.join(&path_in_home);
    let bytes = row::read(home, &path_in_home)?.bytes;
    if blake3::hash(&bytes).to_string() != version {
        return Err(CantLink::FileChanged);
    }
    let broken = |error: tako_protocol::storage::FileError| CantLink::BrokenFields(error.message);
    let text = text_of(&path, &bytes).map_err(broken)?;
    let now = links_of(&path, &bytes).map_err(broken)?;
    if now == *links {
        return Ok(());
    }
    let new = with_links(text, &now, links)
        .map_err(|_| CantLink::Failed("tako can't write these fields".to_string()))?;
    if links_of(&path, new.as_bytes()).map_err(broken)? != *links {
        return Err(CantLink::Failed("tako can't write this link".to_string()));
    }
    place::find(home, &path_in_home, Missing::IsAnError)?.replace(new.as_bytes())?;
    Ok(())
}

fn are_right(links: &NoteLinks) -> bool {
    let is_inside = |path: &String| {
        let path = path.strip_suffix('/').unwrap_or(path);
        path.split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.contains('\0'))
    };
    let has_words = |text: &String| !text.trim().is_empty();
    links.repo.as_ref().is_none_or(|repo| has_words(&repo.0))
        && (links.repo.is_some() || links.code.is_empty())
        && links.code.iter().all(is_inside)
        && links.concepts.iter().all(has_words)
}

fn links_of(path: &Path, bytes: &[u8]) -> Result<NoteLinks, tako_protocol::storage::FileError> {
    let fields = NoteFile::of(path, bytes).fields?;
    Ok(NoteLinks {
        repo: fields.repo,
        code: fields.code,
        concepts: fields.concepts,
    })
}

fn with_links(text: &str, now: &NoteLinks, links: &NoteLinks) -> Result<String, EditError> {
    let written = Written::of(text);
    let has_windows_lines = written.opening.ends_with("\r\n");
    let mut yaml = written.yaml.replace("\r\n", "\n");
    let changes = [
        ("repo", json!(now.repo), json!(links.repo)),
        ("code", list(&now.code), list(&links.code)),
        ("concepts", list(&now.concepts), list(&links.concepts)),
    ];
    for (name, old, new) in changes {
        if old != new {
            yaml = set_value(&yaml, &[name.to_string()], &new)?;
        }
    }
    if yaml.trim().is_empty() || yaml.trim() == "{}" {
        return Ok(written.without_fields());
    }
    if !yaml.ends_with('\n') {
        yaml.push('\n');
    }
    if has_windows_lines {
        yaml = yaml.replace('\n', "\r\n");
    }
    Ok([&written.opening, &yaml, &written.closing, written.body].concat())
}

fn list(items: &[String]) -> Value {
    match items {
        [] => Value::Null,
        some => json!(some),
    }
}

struct Written<'a> {
    opening: String,
    yaml: &'a str,
    closing: String,
    body: &'a str,
}

impl Written<'_> {
    fn of(text: &str) -> Written<'_> {
        let split = split_frontmatter(text).ok();
        let Some((yaml, body)) = split.and_then(|own| own.yaml.map(|yaml| (yaml, own.body))) else {
            let is_windows = text.split_inclusive('\n').next();
            let line_end = match is_windows {
                Some(line) if line.ends_with("\r\n") => "\r\n",
                _ => "\n",
            };
            return Written {
                opening: format!("{MARKER}{line_end}"),
                yaml: "",
                closing: format!("{MARKER}{line_end}{line_end}"),
                body: text,
            };
        };
        let head = &text[..text.len() - body.len()];
        let closing = head.split_inclusive('\n').next_back().unwrap_or_default();
        let opening = &head[..head.len() - closing.len() - yaml.len()];
        Written {
            opening: opening.to_string(),
            yaml,
            closing: closing.to_string(),
            body,
        }
    }

    fn without_fields(&self) -> String {
        let body = self.body;
        let after_the_gap = body
            .strip_prefix("\r\n")
            .or_else(|| body.strip_prefix('\n'));
        after_the_gap.unwrap_or(body).to_string()
    }
}

pub fn find_repos(query: &str, repos: Vec<RepoId>) -> Vec<RepoId> {
    let names: Vec<&str> = repos.iter().map(|repo| repo.0.as_str()).collect();
    best(query, &names, MOST_PLACES)
        .into_iter()
        .map(|index| repos[index].clone())
        .collect()
}

pub fn find_concepts(query: &str, concepts: &Concepts) -> Vec<String> {
    let mut names: Vec<&str> = concepts
        .concepts
        .iter()
        .map(|concept| concept.name.as_str())
        .collect();
    names.sort_unstable_by_key(|name| name.to_lowercase());
    best(query, &names, MOST_CONCEPTS)
        .into_iter()
        .map(|index| names[index].to_string())
        .collect()
}

pub fn find_code<P: AsRef<str>>(query: &str, files: &[P]) -> Vec<CodeToLink> {
    let files = files.iter().map(AsRef::as_ref);
    let mut folders: Vec<&str> = files.clone().flat_map(folders_above).collect();
    folders.sort_unstable();
    folders.dedup();
    if query.trim().is_empty() {
        let on_top = folders.iter().filter(|folder| !folder.contains('/'));
        return on_top.take(MOST_PLACES).map(|path| folder(path)).collect();
    }
    let folder_count = folders.len();
    let paths: Vec<&str> = folders.into_iter().chain(files).collect();
    best(query, &paths, MOST_PLACES)
        .into_iter()
        .map(|index| match index < folder_count {
            true => folder(paths[index]),
            false => CodeToLink::File {
                path: paths[index].to_string(),
            },
        })
        .collect()
}

fn folder(path: &str) -> CodeToLink {
    CodeToLink::Folder {
        path: format!("{path}/"),
    }
}

fn folders_above(file: &str) -> impl Iterator<Item = &str> {
    file.match_indices('/').map(|(end, _)| &file[..end])
}

fn best(query: &str, names: &[&str], most: usize) -> Vec<usize> {
    if query.trim().is_empty() {
        return (0..names.len().min(most)).collect();
    }
    tako_search::rank(query, names, most)
        .into_iter()
        .map(|found| found.index)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::learner::concepts::Concept;
    use crate::notes::NOTES;

    const LINKED: &str = "---
by: you # me
mood: happy
repo: github.com/example/api
code:
    - src/sync.ts # the retry
---

# Keys
";

    fn links(repo: Option<&str>, code: &[&str], concepts: &[&str]) -> NoteLinks {
        let owned = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        NoteLinks {
            repo: repo.map(|repo| RepoId(repo.to_string())),
            code: owned(code),
            concepts: owned(concepts),
        }
    }

    fn linked(text: &str, links: &NoteLinks) -> Result<String, CantLink> {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(NOTES)).unwrap();
        let path = home.path().join(NOTES).join("keys.md");
        fs::write(&path, text).unwrap();
        let version = blake3::hash(text.as_bytes()).to_string();
        set(home.path(), &NoteId("keys".to_string()), &version, links)?;
        Ok(fs::read_to_string(path).unwrap())
    }

    #[test]
    fn a_link_leaves_your_comments_your_fields_and_your_text() {
        let new = links(
            Some("github.com/example/api"),
            &["src/sync.ts"],
            &["idempotency", "a: b # c"],
        );
        let text = linked(LINKED, &new).unwrap();
        for kept in [
            "by: you # me\n",
            "mood: happy\n",
            "- src/sync.ts # the retry\n",
        ] {
            assert!(text.contains(kept), "{text}");
        }
        assert!(text.ends_with("---\n\n# Keys\n"), "{text}");
    }

    #[test]
    fn a_note_with_only_text_gets_fields_and_loses_them_again() {
        for text in ["# Keys\n\nMore.\n", "# Keys\r\n\r\nMore.\r\n", ""] {
            let new = links(Some("github.com/example/api"), &["src/"], &[]);
            let with_fields = linked(text, &new).unwrap();
            assert!(with_fields.starts_with("---"), "{with_fields}");
            let has_windows_lines = text.contains("\r\n");
            assert_eq!(with_fields.contains("---\r\n"), has_windows_lines);
            assert_eq!(linked(&with_fields, &NoteLinks::default()).unwrap(), text);
        }
    }

    #[test]
    fn windows_lines_stay() {
        let text = LINKED.replace('\n', "\r\n");
        let new = links(Some("github.com/example/api"), &[], &["keys"]);
        let linked = linked(&text, &new).unwrap();
        assert_eq!(linked.matches('\n').count(), linked.matches("\r\n").count());
    }

    #[test]
    fn wrong_links_and_broken_fields_change_nothing() {
        for wrong in [
            links(None, &["src/sync.ts"], &[]),
            links(Some("github.com/example/api"), &["../secrets"], &[]),
            links(Some("github.com/example/api"), &["/etc/hosts"], &[]),
            links(Some(" "), &[], &[]),
            links(None, &[], &[""]),
        ] {
            let refused = linked(LINKED, &wrong);
            assert!(matches!(refused, Err(CantLink::WrongLinks)), "{wrong:?}");
        }
        let broken = linked("---\nrepo: [a\n---\n", &links(None, &[], &["keys"]));
        assert!(matches!(broken, Err(CantLink::BrokenFields(_))));
    }

    #[test]
    fn a_file_that_changed_since_is_refused() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(NOTES)).unwrap();
        fs::write(home.path().join(NOTES).join("keys.md"), "new").unwrap();
        let old = blake3::hash(b"old").to_string();
        let keys = NoteId("keys".to_string());
        let refused = set(home.path(), &keys, &old, &NoteLinks::default());
        assert!(matches!(refused, Err(CantLink::FileChanged)));
        let gone = NoteId("gone".to_string());
        let refused = set(home.path(), &gone, &old, &NoteLinks::default());
        assert!(matches!(refused, Err(CantLink::NoNote)));
    }

    #[test]
    fn code_is_the_top_folders_until_you_type() {
        let files = [
            "lib/keys.ts",
            "routes/sync.ts",
            "routes/sync/retry.ts",
            "a.md",
        ];
        assert_eq!(find_code("", &files), [folder("lib"), folder("routes")]);
        let found = find_code("sync", &files);
        assert!(found.contains(&folder("routes/sync")), "{found:?}");
        let file = CodeToLink::File {
            path: "routes/sync.ts".to_string(),
        };
        assert!(found.contains(&file), "{found:?}");
        assert_eq!(find_code("kafka", &files), []);
    }

    #[test]
    fn repos_and_concepts_are_found_by_name() {
        let repos = ["github.com/example/web", "github.com/example/api"];
        let repos: Vec<RepoId> = repos.map(|repo| RepoId(repo.to_string())).into();
        assert_eq!(find_repos("", repos.clone()), repos);
        assert_eq!(find_repos("api", repos.clone()), [repos[1].clone()]);
        let concept = |name: &str| Concept {
            name: name.to_string(),
            ..Concept::default()
        };
        let concepts = Concepts {
            concepts: vec![concept("OAuth"), concept("idempotency")],
        };
        assert_eq!(find_concepts("", &concepts), ["idempotency", "OAuth"]);
        assert_eq!(find_concepts("oau", &concepts), ["OAuth"]);
    }
}
