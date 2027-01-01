use std::path::Path;

use tako_protocol::arm::ArmId;
use tako_protocol::index::{DocKind, DocsSearchParams};
use tako_protocol::storage::RepoId;
use tako_redact::{redact, redact_counted};

use super::bot_tools::Reach;
use super::output::{self, Around};
use super::tools::READ;
use super::untrusted::Blocks;
use crate::attach_methods::arm_record;
use crate::daemon::Daemon;
use crate::index::search::snippet_in;
use crate::index::{ArmDoc, StoreError};
use crate::notes::NoteFile;
use crate::notes::file::{first_bytes, name_of, text_of};
use crate::notes::title::{self, cut};

const MOST_LETTERS_IN_A_SNIPPET: usize = 300;

pub struct NotesFor {
    repos: Option<Vec<RepoId>>,
    knowledge_files: bool,
}

impl NotesFor {
    pub fn arm(daemon: &Daemon, arm: &ArmId) -> NotesFor {
        let reach = Reach::of(daemon, arm);
        let session = arm_record(daemon, arm).ok().map(|(file, _)| file);
        let session = session.filter(|_| reach.notes);
        NotesFor {
            knowledge_files: reach.library,
            repos: session.map(|file| file.repos.into_iter().map(|own| own.repo).collect()),
        }
    }

    pub fn search(
        &self,
        daemon: &Daemon,
        query: &str,
        limit: Option<u32>,
    ) -> Result<Vec<ArmDoc>, StoreError> {
        let mut kinds = Vec::new();
        kinds.extend(self.knowledge_files.then_some(DocKind::Knowledge));
        kinds.extend(self.repos.is_some().then_some(DocKind::Note));
        if kinds.is_empty() {
            return Ok(Vec::new());
        }
        let params = DocsSearchParams {
            query: query.to_string(),
            kinds,
            limit,
            ..DocsSearchParams::default()
        };
        let repos = self.repos.as_deref().unwrap_or_default();
        daemon
            .storage()
            .index()
            .search_docs_for_an_arm(&params, repos)
    }

    pub fn whole_text(&self, path: &Path, known_values: &[String]) -> Option<String> {
        let repos = self.repos.as_ref()?;
        let bytes = first_bytes(path).ok()?;
        let fields = NoteFile::of(path, &bytes).fields.ok()?;
        if fields.repo.is_some_and(|repo| !repos.contains(&repo)) {
            return None;
        }
        let text = text_of(path, &bytes).ok()?;
        Some(redact(text, known_values))
    }
}

pub fn blocks() -> Result<Blocks, String> {
    Blocks::of("note", "Notes").map_err(|error| format!("tako can't mark your notes: {error}."))
}

pub fn part(blocks: &Blocks, text: &str, offset: usize) -> String {
    let around = Around {
        tool: READ,
        above: &format!("{}\n\n{}", blocks.first_line(), blocks.open()),
        below: &blocks.close(),
    };
    output::part(text, offset, &around)
}

pub fn found(
    blocks: &Blocks,
    note: &ArmDoc,
    query: &str,
    known_values: &[String],
) -> Option<String> {
    let hit = &note.hit;
    let shown = safe_words(note, query, known_values)?;
    let by = hit.author.as_deref().unwrap_or_default();
    let repo = hit.repo.as_ref().map(|repo| format!(", {repo}"));
    Some(blocks.around(&format!(
        "{}\n{} ({}, by {by}{})\n{}",
        shown.title,
        hit.path.display(),
        hit.kind.as_str(),
        repo.unwrap_or_default(),
        cut(&shown.snippet, MOST_LETTERS_IN_A_SNIPPET),
    )))
}

struct Shown {
    title: String,
    snippet: String,
}

fn safe_words(note: &ArmDoc, query: &str, known_values: &[String]) -> Option<Shown> {
    let safe = redact_counted(&note.text, known_values);
    if safe.removed == 0 {
        return Some(Shown {
            title: redact(&note.hit.title, known_values),
            snippet: note.hit.snippet.clone(),
        });
    }
    let title = title::of(&safe.text).map_or_else(
        || redact(&name_of(&note.hit.path), known_values),
        |titled| titled.title,
    );
    let snippet = snippet_in(&title, &safe.text, query)
        .inspect_err(|error| tracing::warn!(%error, "can't search a note with a secret"))
        .ok()??;
    Some(Shown { title, snippet })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::index::DocHit;
    use tako_protocol::note::NoteId;
    use tako_testkit::sample;

    use super::*;
    use crate::config::Config;
    use crate::mcp::output::MAX_CHARS;

    const REPO: &str = "github.com/example/api";

    fn repo(id: &str) -> RepoId {
        RepoId(id.to_string())
    }

    fn an_arm_in(repos: &[&str]) -> NotesFor {
        NotesFor {
            knowledge_files: true,
            repos: Some(repos.iter().map(|id| repo(id)).collect()),
        }
    }

    fn found_doc(title: &str, text: &str, snippet: &str) -> ArmDoc {
        ArmDoc {
            hit: DocHit {
                path: PathBuf::from("/home/.tako/notes/keys.md"),
                kind: DocKind::Note,
                note: Some(NoteId("keys".to_string())),
                title: title.to_string(),
                snippet: snippet.to_string(),
                bot: None,
                repo: Some(repo(REPO)),
                author: Some("you".to_string()),
                created: None,
            },
            text: text.to_string(),
        }
    }

    fn read_as(notes: &NotesFor, text: &str) -> Option<String> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("keys.md");
        std::fs::write(&path, text).unwrap();
        notes.whole_text(&path, &[])
    }

    #[test]
    fn an_arm_reads_a_note_of_its_repos_and_one_with_no_repo() {
        let arm = an_arm_in(&[REPO]);
        let own = format!("---\nrepo: {REPO}\n---\nText\n");
        assert_eq!(read_as(&arm, &own), Some(own.clone()));
        assert!(read_as(&arm, "Text\n").is_some());
        assert!(read_as(&an_arm_in(&[]), "Text\n").is_some());
        assert_eq!(read_as(&an_arm_in(&[]), &own), None);
        assert_eq!(
            read_as(&arm, "---\nrepo: github.com/example/web\n---\nText\n"),
            None
        );
    }

    #[test]
    fn a_note_with_broken_fields_reaches_no_arm() {
        let arm = an_arm_in(&[REPO]);
        for text in [
            "---\nrepo: [a\n---\nText\n".to_string(),
            format!("---\nrepo: {REPO}\nText\n"),
            "a".repeat(crate::notes::file::MAX_NOTE_BYTES + 1),
        ] {
            assert_eq!(read_as(&arm, &text), None);
        }
    }

    #[test]
    fn a_bot_gets_no_notes_because_it_has_no_session() {
        let home = tempfile::tempdir().unwrap();
        let daemon = Daemon::new(Config::new(home.path().to_path_buf()));
        let bot = NotesFor::arm(&daemon, &ArmId("triage".to_string()));
        assert_eq!(read_as(&bot, "Text\n"), None);
        assert!(bot.repos.is_none());
    }

    #[test]
    fn a_result_names_who_wrote_it_and_its_repo_inside_its_block() {
        let blocks = blocks().unwrap();
        let note = found_doc("Keys", "# Keys\n\nThe same key.\n", "The same **key**.");
        assert_eq!(
            found(&blocks, &note, "key", &[]).unwrap(),
            blocks.around(&format!(
                "Keys\n/home/.tako/notes/keys.md (note, by you, {REPO})\nThe same **key**."
            ))
        );
    }

    #[test]
    fn a_secret_that_a_cut_split_shows_no_part() {
        let blocks = blocks().unwrap();
        let known = ["blue door 42".to_string()];
        let text = "# Deploy with blue door 42 today\n\nThe staging deploy takes blue door 42.\n";
        let note = found_doc("Deploy with blue do…", text, "…door 42.");
        let shown = found(&blocks, &note, "deploy", &known).unwrap();
        assert!(
            shown.contains("**Deploy** with [REDACTED] today"),
            "{shown}"
        );
        for part in ["blue", "door", "42."] {
            assert!(!shown.contains(part), "{shown}");
        }
    }

    #[test]
    fn a_search_for_the_secret_itself_finds_nothing() {
        let blocks = blocks().unwrap();
        let token = sample::github_token();
        let text = format!("# Deploy\n\nUse {token} here.\n");
        let note = found_doc("Deploy", &text, "Use **…");
        let start: String = token.chars().take(8).collect();
        assert_eq!(found(&blocks, &note, &start, &[]), None);
        assert!(found(&blocks, &note, "deploy", &[]).is_some());
    }

    #[test]
    fn a_result_is_never_so_long_that_its_block_stays_open() {
        let blocks = blocks().unwrap();
        let long = "a".repeat(100_000);
        let note = found_doc("Keys", &long, &long);
        let shown = found(&blocks, &note, "a", &[]).unwrap();
        assert!(shown.chars().count() < MAX_CHARS / 4);
        assert!(shown.ends_with(&blocks.close()));
    }

    #[test]
    fn each_part_of_a_long_note_is_a_whole_block() {
        let blocks = blocks().unwrap();
        let text = "Ação. ".repeat(4_000);
        let mut offset = 0;
        let mut joined = String::new();
        while joined.chars().count() < text.chars().count() {
            let part = part(&blocks, &text, offset);
            assert!(part.chars().count() <= MAX_CHARS);
            let (_, rest) = part.split_once(&format!("\n\n{}", blocks.open())).unwrap();
            let (kept, _) = rest.split_once(&blocks.close()).unwrap();
            joined.push_str(kept);
            offset = joined.chars().count();
        }
        assert_eq!(joined, text);
    }
}
