use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use tako_protocol::storage::RepoId;
use tako_protocol::trust::{RepoTrust, TrustChange, TrustState};

use super::diff::line_diff;
use super::digest::{self, Hashes};
use super::files::{self, AgentConfig, ConfigFile, Content};
use super::record::{self, TrustRecord};
use super::summary;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub files: Vec<ConfigFile>,
    pub hashes: Hashes,
    pub digest: String,
    pub linked: Vec<PathBuf>,
}

impl Snapshot {
    pub fn take(folder: &Path, agents: &[AgentConfig]) -> Snapshot {
        let found = files::collect(folder, agents);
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

    fn text_of(&self, path: &str) -> String {
        self.files
            .iter()
            .find(|file| file.path == path)
            .and_then(|file| match &file.content {
                Content::Text(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
                Content::Ignored(_) | Content::Unreadable(_) => None,
            })
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub snapshot: Snapshot,
    pub record: Option<TrustRecord>,
    pub state: TrustState,
}

pub fn look(home: &Path, folder: &Path, repo: Option<&RepoId>, agents: &[AgentConfig]) -> Look {
    let snapshot = Snapshot::take(folder, agents);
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
    warnings: Vec<String>,
) -> RepoTrust {
    let changes = match (repo, &look.record) {
        (Some(repo), Some(record)) if look.state == TrustState::Changed => {
            changes(home, repo, &look.snapshot, record)
        }
        _ => Vec::new(),
    };
    RepoTrust {
        folder: folder.to_path_buf(),
        repo: repo.cloned(),
        state: look.state,
        digest: look.snapshot.digest.clone(),
        items: look.snapshot.files.iter().map(summary::item).collect(),
        changes,
        warnings,
    }
}

fn changes(
    home: &Path,
    repo: &RepoId,
    snapshot: &Snapshot,
    record: &TrustRecord,
) -> Vec<TrustChange> {
    let paths: BTreeSet<&String> = record.files.keys().chain(snapshot.hashes.keys()).collect();
    paths
        .into_iter()
        .filter(|path| record.files.get(*path) != snapshot.hashes.get(*path))
        .map(|path| {
            let trusted = record::trusted_copy(home, repo, path).unwrap_or_default();
            TrustChange {
                path: PathBuf::from(path),
                lines: line_diff(&String::from_utf8_lossy(&trusted), &snapshot.text_of(path)),
            }
        })
        .collect()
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
        record::write(home, &repo(), &Snapshot::take(folder, &[claude()]).files).unwrap();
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
            Vec::new(),
        );
        assert_eq!(report.changes.len(), 1);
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
