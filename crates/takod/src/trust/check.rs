use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::RepoId;
use tako_protocol::trust::{ChangeKind, RepoTrust, TrustItem, TrustState};

use super::change::{self, Compared};
use super::digest::{self, Hashes};
use super::files::{self, AgentConfig, ConfigFile, Content, Found};
use super::record::{self, TrustRecord};
use super::shown::FirstLines;
use super::summary;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub files: Vec<ConfigFile>,
    pub hashes: Hashes,
    pub digest: String,
    pub linked: Vec<PathBuf>,
}

impl Snapshot {
    pub fn take(home: &Path, folder: &Path, agents: &[AgentConfig]) -> Snapshot {
        Snapshot::of(files::collect(home, folder, agents))
    }

    pub fn take_agents_only(folder: &Path, agents: &[AgentConfig]) -> Snapshot {
        Snapshot::of(files::collect_agents_only(folder, agents))
    }

    fn of(found: Found) -> Snapshot {
        let hashes = digest::hashes(&found.files);
        Snapshot {
            digest: digest::digest(&hashes),
            files: found.files,
            hashes,
            linked: found.linked,
        }
    }

    pub fn unreadable(&self) -> Option<&ConfigFile> {
        self.files
            .iter()
            .find(|file| matches!(file.content, Content::Unreadable(_)))
    }

    pub fn file(&self, path: &str) -> Option<&ConfigFile> {
        self.files.iter().find(|file| file.path == path)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub snapshot: Snapshot,
    pub record: Option<TrustRecord>,
    pub state: TrustState,
}

pub fn look(home: &Path, folder: &Path, repo: Option<&RepoId>, agents: &[AgentConfig]) -> Look {
    let snapshot = Snapshot::take(home, folder, agents);
    let record = repo.and_then(|repo| record::read(home, repo));
    let state = state(&snapshot, record.as_ref());
    Look {
        snapshot,
        record,
        state,
    }
}

pub fn state(snapshot: &Snapshot, record: Option<&TrustRecord>) -> TrustState {
    if snapshot.files.is_empty() {
        return TrustState::None;
    }
    match record {
        None => TrustState::Untrusted,
        Some(record) if record.digest == snapshot.digest && snapshot.unreadable().is_none() => {
            TrustState::Trusted
        }
        Some(_) => TrustState::Changed,
    }
}

pub fn report(
    home: &Path,
    folder: &Path,
    repo: Option<&RepoId>,
    look: &Look,
    agents: &[AgentConfig],
) -> RepoTrust {
    let mut first_lines = FirstLines::default();
    RepoTrust {
        folder: folder.to_path_buf(),
        arm: None,
        repo: repo.cloned(),
        state: look.state,
        digest: look.snapshot.digest.clone(),
        items: items(&look.snapshot, RepoOrFolder::of(repo), &mut first_lines),
        changes: changed_paths(look)
            .into_iter()
            .filter_map(|path| compared(home, repo, look, agents, path))
            .map(|compared| first_lines.change(change::change(compared)))
            .collect(),
    }
}

pub fn items(
    snapshot: &Snapshot,
    own: RepoOrFolder,
    first_lines: &mut FirstLines,
) -> Vec<TrustItem> {
    snapshot
        .files
        .iter()
        .map(|file| first_lines.item(summary::item(file, own)))
        .collect()
}

fn changed_paths(look: &Look) -> BTreeSet<&str> {
    let Some(record) = look.record.as_ref() else {
        return BTreeSet::new();
    };
    let found = &look.snapshot.hashes;
    record
        .files
        .keys()
        .chain(found.keys())
        .filter(|path| record.files.get(*path) != found.get(*path))
        .map(String::as_str)
        .collect()
}

pub fn compared<'a>(
    home: &Path,
    repo: Option<&RepoId>,
    look: &'a Look,
    agents: &[AgentConfig],
    path: &'a str,
) -> Option<Compared<'a>> {
    let record = look.record.as_ref()?;
    let after = look.snapshot.file(path);
    let kind = match (record.files.contains_key(path), after) {
        (true, Some(_)) => ChangeKind::Changed,
        (true, None) => ChangeKind::Removed,
        (false, _) => ChangeKind::New,
    };
    Some(Compared {
        own: RepoOrFolder::of(repo),
        path,
        agents: files::agents_that_load(path, agents),
        kind,
        before: record::trusted_copy(home, repo?, path),
        after,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tako_protocol::trust::LineChange;

    use super::*;

    fn repo() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    fn write(folder: &Path, path: &str, text: &str) {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn claude() -> AgentConfig {
        AgentConfig {
            shown_name: "claude-code".to_string(),
            paths: vec![".claude/settings.json".to_string()],
        }
    }

    fn trust(home: &Path, folder: &Path) {
        record::write(
            home,
            &repo(),
            &Snapshot::take(home, folder, &[claude()]).files,
        )
        .unwrap();
    }

    #[test]
    fn a_repo_with_no_config_is_none() {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(
            look(home.path(), folder.path(), Some(&repo()), &[claude()]).state,
            TrustState::None
        );
    }

    #[test]
    fn a_repo_you_never_trusted_is_untrusted() {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), ".agents/mcp.json", "{}");
        assert_eq!(
            look(home.path(), folder.path(), Some(&repo()), &[claude()]).state,
            TrustState::Untrusted
        );
    }

    #[test]
    fn a_repo_with_only_an_agents_config_is_untrusted() {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), ".claude/settings.json", "{}");
        assert_eq!(
            look(home.path(), folder.path(), Some(&repo()), &[claude()]).state,
            TrustState::Untrusted
        );
    }

    #[test]
    fn a_changed_agent_config_after_trust_is_changed() {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), ".claude/settings.json", "{}");
        trust(home.path(), folder.path());
        write(
            folder.path(),
            ".claude/settings.json",
            "{\"hooks\": {\"Stop\": []}}",
        );
        assert_eq!(
            look(home.path(), folder.path(), Some(&repo()), &[claude()]).state,
            TrustState::Changed
        );
    }

    #[test]
    fn takos_own_write_keeps_a_repo_with_agent_config_trusted() {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), ".claude/settings.json", "{}");
        write(folder.path(), ".agents/mcp.json", "{}");
        trust(home.path(), folder.path());
        let after = r#"{"mcpServers": {"docs": {"url": "https://example.com/mcp"}}}"#;
        let recorded = record::record_own_write(
            home.path(),
            &repo(),
            ".agents/mcp.json",
            Some(b"{}"),
            after.as_bytes(),
        )
        .unwrap();
        write(folder.path(), ".agents/mcp.json", after);
        assert!(recorded);
        assert_eq!(
            look(home.path(), folder.path(), Some(&repo()), &[claude()]).state,
            TrustState::Trusted
        );
    }

    #[test]
    fn a_trusted_repo_stays_trusted_until_a_file_changes() {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), ".agents/mcp.json", "{}");
        trust(home.path(), folder.path());
        assert_eq!(
            look(home.path(), folder.path(), Some(&repo()), &[claude()]).state,
            TrustState::Trusted
        );
        write(
            folder.path(),
            ".tako/bots/triage.md",
            "---\nname: triage\n---\n",
        );
        assert_eq!(
            look(home.path(), folder.path(), Some(&repo()), &[claude()]).state,
            TrustState::Changed
        );
    }

    #[test]
    fn a_changed_file_shows_a_line_diff_against_the_trusted_copy() {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        write(
            folder.path(),
            ".agents/mcp.json",
            "{\n\"command\": \"a\"\n}\n",
        );
        trust(home.path(), folder.path());
        write(
            folder.path(),
            ".agents/mcp.json",
            "{\n\"command\": \"b\"\n}\n",
        );
        let found = look(home.path(), folder.path(), Some(&repo()), &[claude()]);
        let report = report(
            home.path(),
            folder.path(),
            Some(&repo()),
            &found,
            &[claude()],
        );
        assert_eq!(report.changes.len(), 1);
        assert_eq!(report.changes[0].kind, ChangeKind::Changed);
        let changed: Vec<(LineChange, &str)> = report.changes[0]
            .lines
            .iter()
            .map(|line| (line.change, line.text.as_str()))
            .collect();
        assert_eq!(
            changed,
            [
                (LineChange::Same, "{"),
                (LineChange::Removed, "\"command\": \"a\""),
                (LineChange::Added, "\"command\": \"b\""),
                (LineChange::Same, "}"),
            ]
        );
    }

    #[test]
    fn a_new_file_and_a_removed_one_name_the_agent_that_loads_them() {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), ".claude/settings.json", "{}\n");
        trust(home.path(), folder.path());
        fs::remove_file(folder.path().join(".claude/settings.json")).unwrap();
        write(folder.path(), ".agents/mcp.json", "{}\n");
        let found = look(home.path(), folder.path(), Some(&repo()), &[claude()]);
        let changes = report(
            home.path(),
            folder.path(),
            Some(&repo()),
            &found,
            &[claude()],
        )
        .changes;
        let shown: Vec<(ChangeKind, u32, u32, usize)> = changes
            .iter()
            .map(|change| {
                (
                    change.kind,
                    change.added,
                    change.removed,
                    change.agents.len(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [(ChangeKind::New, 1, 0, 0), (ChangeKind::Removed, 0, 1, 1)]
        );
    }

    #[test]
    fn a_folder_with_no_repo_id_is_never_trusted() {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), ".agents/mcp.json", "{}");
        assert_eq!(
            look(home.path(), folder.path(), None, &[claude()]).state,
            TrustState::Untrusted
        );
    }
}
