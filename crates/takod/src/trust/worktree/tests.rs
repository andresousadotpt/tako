use tako_protocol::trust::LineChange;

use super::*;
use crate::trust::files::MAX_ENTRIES;

const HOOK: &str = ".claude/hooks/format.sh";
const SETTINGS: &str = ".claude/settings.json";
const LOCAL_SETTINGS: &str = ".claude/settings.local.json";

struct Repo {
    home: tempfile::TempDir,
    folder: tempfile::TempDir,
    worktree: tempfile::TempDir,
}

fn agent(paths: &[&str]) -> AgentConfig {
    AgentConfig {
        shown_name: "Claude Code".to_string(),
        paths: paths.iter().map(|path| path.to_string()).collect(),
    }
}

fn claude() -> AgentConfig {
    agent(&[SETTINGS, LOCAL_SETTINGS, ".claude/hooks", ".mcp.json"])
}

fn write_file(folder: &Path, path: &str, text: &str) {
    let path = folder.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

impl Repo {
    fn new() -> Repo {
        Repo {
            home: tempfile::tempdir().unwrap(),
            folder: tempfile::tempdir().unwrap(),
            worktree: tempfile::tempdir().unwrap(),
        }
    }

    fn with_a_trusted_hook(text: &str) -> Repo {
        let repo = Repo::new();
        repo.write_in_folder(HOOK, text);
        repo.trust_folder();
        repo
    }

    fn with_a_worktree(text: &str) -> Repo {
        let repo = Repo::with_a_trusted_hook(text);
        repo.git_makes_the_worktree(&[(HOOK, text)]);
        assert!(repo.start().passes());
        repo
    }

    fn write_in_folder(&self, path: &str, text: &str) {
        write_file(self.folder.path(), path, text);
    }

    fn write_in_worktree(&self, path: &str, text: &str) {
        write_file(self.worktree.path(), path, text);
    }

    fn remove_from_worktree(&self, path: &str) {
        fs::remove_file(self.worktree.path().join(path)).unwrap();
    }

    fn trust_folder(&self) {
        let snapshot = Snapshot::take(self.home.path(), self.folder.path(), &[claude()]);
        record::write(self.home.path(), &self.place().repo, &snapshot.files).unwrap();
    }

    fn git_makes_the_worktree(&self, files: &[(&str, &str)]) {
        for (path, text) in files {
            self.write_in_worktree(path, text);
        }
        let place = self.place();
        remember_new(
            self.home.path(),
            &place.session,
            &place.worktree,
            &[claude()],
        )
        .unwrap();
    }

    fn place(&self) -> ArmPlace {
        ArmPlace {
            session: SessionId("retry".to_string()),
            folder: self.folder.path().to_path_buf(),
            worktree: self.worktree.path().to_path_buf(),
            repo: RepoId("github.com/acme/api".to_string()),
            agent: claude(),
        }
    }

    fn look(&self) -> Look {
        look(self.home.path(), &self.place())
    }

    fn start(&self) -> Look {
        let look = self.look();
        keep_what_passed(self.home.path(), &self.place(), &look).unwrap();
        look
    }

    fn trust_worktree(&self) {
        trust(self.home.path(), &self.place(), &self.look()).unwrap();
    }

    fn record(&self) -> Option<WorktreeRecord> {
        let place = self.place();
        read(self.home.path(), &place.session, &place.worktree)
    }

    fn report(&self) -> RepoTrust {
        let arm = ArmId("writer-1".to_string());
        report(self.home.path(), &arm, &self.place(), &self.look())
    }
}

#[test]
fn a_worktree_with_what_you_trusted_passes() {
    let repo = Repo::with_a_trusted_hook("make fmt\n");
    repo.git_makes_the_worktree(&[(HOOK, "make fmt\n")]);
    assert_eq!(repo.start().state(), TrustState::Trusted);
}

#[test]
fn a_file_git_ignores_may_be_missing_in_the_worktree() {
    let repo = Repo::new();
    repo.write_in_folder(HOOK, "make fmt\n");
    repo.write_in_folder(LOCAL_SETTINGS, "{}\n");
    repo.trust_folder();
    repo.git_makes_the_worktree(&[(HOOK, "make fmt\n")]);
    assert!(repo.start().passes());
}

#[test]
fn a_committed_version_you_trusted_before_passes_while_your_folder_has_newer_changes() {
    let repo = Repo::with_a_trusted_hook("make fmt\n");
    repo.write_in_folder(HOOK, "make lint\n");
    repo.trust_folder();
    repo.git_makes_the_worktree(&[(HOOK, "make fmt\n")]);
    assert!(repo.start().passes());
}

#[test]
fn a_version_from_git_that_you_never_trusted_asks_once_for_that_content() {
    let repo = Repo::with_a_trusted_hook("make lint\n");
    repo.git_makes_the_worktree(&[(HOOK, "make fmt\n")]);
    assert_eq!(repo.start().failing, [HOOK]);
    repo.trust_worktree();
    assert!(repo.start().passes());

    let other = Repo {
        worktree: tempfile::tempdir().unwrap(),
        ..repo
    };
    other.git_makes_the_worktree(&[(HOOK, "make fmt\n")]);
    assert!(other.start().passes());
}

#[test]
fn a_worktree_keeps_passing_when_you_trust_a_newer_version_in_your_folder() {
    let repo = Repo::with_a_worktree("make fmt\n");
    repo.write_in_folder(HOOK, "make lint\n");
    repo.trust_folder();
    assert!(repo.start().passes());
}

#[test]
fn a_merge_that_brings_your_folders_version_passes() {
    let repo = Repo::with_a_worktree("make fmt\n");
    repo.write_in_folder(HOOK, "make lint\n");
    repo.trust_folder();
    repo.write_in_worktree(HOOK, "make lint\n");
    assert!(repo.start().passes());
}

#[test]
fn a_merge_that_brings_another_version_asks() {
    let repo = Repo::with_a_worktree("make fmt\n");
    repo.write_in_worktree(HOOK, "make check\n");
    assert_eq!(repo.start().failing, [HOOK]);
}

#[test]
fn a_file_added_in_the_worktree_asks() {
    let repo = Repo::with_a_worktree("make fmt\n");
    repo.write_in_worktree(".mcp.json", "{}\n");
    assert_eq!(repo.start().failing, [".mcp.json"]);
}

#[test]
fn a_file_removed_in_the_worktree_asks_until_you_trust_that() {
    let repo = Repo::with_a_worktree("make fmt\n");
    repo.remove_from_worktree(HOOK);
    assert_eq!(repo.start().failing, [HOOK]);
    assert_eq!(repo.start().failing, [HOOK]);
    repo.trust_worktree();
    assert_eq!(repo.start().state(), TrustState::None);
}

#[test]
fn a_file_that_is_gone_from_your_folder_too_may_go() {
    let repo = Repo::with_a_worktree("make fmt\n");
    fs::remove_file(repo.folder.path().join(HOOK)).unwrap();
    repo.trust_folder();
    repo.remove_from_worktree(HOOK);
    assert!(repo.start().passes());
    assert_eq!(repo.record(), Some(WorktreeRecord::default()));
}

#[test]
fn a_file_back_at_an_older_version_you_trusted_once_asks() {
    let repo = Repo::with_a_trusted_hook("make old\n");
    repo.write_in_folder(HOOK, "make fmt\n");
    repo.trust_folder();
    repo.git_makes_the_worktree(&[(HOOK, "make fmt\n")]);
    assert!(repo.start().passes());
    repo.write_in_worktree(HOOK, "make old\n");
    assert_eq!(repo.start().failing, [HOOK]);
    repo.write_in_folder(HOOK, "make old\n");
    repo.trust_folder();
    assert!(repo.start().passes());
}

#[test]
fn a_file_that_went_on_from_gits_version_doesnt_go_back_to_it() {
    let repo = Repo::with_a_trusted_hook("make fmt\n");
    repo.write_in_folder(HOOK, "make lint\n");
    repo.trust_folder();
    repo.git_makes_the_worktree(&[(HOOK, "make fmt\n")]);
    assert!(repo.start().passes());
    repo.write_in_worktree(HOOK, "make lint\n");
    assert!(repo.start().passes());
    repo.write_in_worktree(HOOK, "make fmt\n");
    assert_eq!(repo.start().failing, [HOOK]);
}

#[test]
fn a_file_that_passes_moves_from_new_to_files() {
    let repo = Repo::with_a_trusted_hook("make fmt\n");
    repo.git_makes_the_worktree(&[(HOOK, "make fmt\n"), (SETTINGS, "{}\n")]);
    let before = repo.record().unwrap();
    assert!(before.files.is_empty());
    assert_eq!(before.new.len(), 2);
    repo.start();
    let after = repo.record().unwrap();
    assert_eq!(after.files.keys().collect::<Vec<_>>(), [HOOK]);
    assert_eq!(after.new.keys().collect::<Vec<_>>(), [SETTINGS]);
}

#[test]
fn a_worktree_with_no_record_is_compared_with_the_repo_alone() {
    let repo = Repo::with_a_trusted_hook("make fmt\n");
    repo.write_in_folder(HOOK, "make lint\n");
    repo.trust_folder();
    repo.write_in_worktree(HOOK, "make fmt\n");
    assert_eq!(repo.start().failing, [HOOK]);
    assert_eq!(repo.record(), None);
    repo.write_in_worktree(HOOK, "make lint\n");
    assert!(repo.start().passes());
    assert!(repo.record().is_some());
}

#[test]
fn a_worktree_with_no_record_and_a_missing_file_asks_until_you_answer() {
    let repo = Repo::with_a_trusted_hook("make fmt\n");
    assert_eq!(repo.start().failing, [HOOK]);
    assert_eq!(repo.start().failing, [HOOK]);
    repo.trust_worktree();
    assert!(repo.start().passes());
}

#[test]
fn only_the_starting_agents_files_count() {
    let repo = Repo::with_a_worktree("make fmt\n");
    repo.write_in_worktree(".codex/config.toml", "model = \"x\"\n");
    repo.write_in_worktree(".tako/permissions.yaml", "allow: []\n");
    repo.write_in_worktree(".agents/mcp.json", "{}\n");
    assert!(repo.start().passes());
}

#[test]
fn a_file_tako_cant_read_never_passes() {
    let repo = Repo::with_a_worktree("make fmt\n");
    let hooks = repo.worktree.path().join(".claude/hooks");
    for index in 0..=MAX_ENTRIES {
        fs::write(hooks.join(format!("{index:05}.sh")), "").unwrap();
    }
    repo.trust_worktree();
    assert!(!repo.look().passes());
}

#[test]
fn trust_in_a_worktree_leaves_your_folders_record() {
    let repo = Repo::with_a_worktree("make fmt\n");
    let before = record::read(repo.home.path(), &repo.place().repo);
    repo.write_in_worktree(HOOK, "make check\n");
    repo.trust_worktree();
    assert!(repo.start().passes());
    assert_eq!(record::read(repo.home.path(), &repo.place().repo), before);
    let history = history::read(repo.home.path(), &repo.place().repo);
    assert!(history.has(HOOK, &repo.look().snapshot.hashes[HOOK]));
}

#[test]
fn a_change_after_your_answer_shows_against_what_passed_here_last() {
    let repo = Repo::with_a_worktree("make fmt\n");
    repo.write_in_worktree(HOOK, "make check\n");
    repo.trust_worktree();
    repo.write_in_worktree(HOOK, "make deploy\n");
    let changes = repo.report().changes;
    let shown: Vec<(LineChange, &str)> = changes[0]
        .lines
        .iter()
        .map(|line| (line.change, line.text.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            (LineChange::Removed, "make check"),
            (LineChange::Added, "make deploy")
        ]
    );
}

#[test]
fn the_report_names_a_new_a_changed_and_a_removed_file() {
    let repo = Repo::new();
    repo.write_in_folder(HOOK, "make fmt\n");
    repo.write_in_folder(SETTINGS, "{}\n");
    repo.trust_folder();
    repo.git_makes_the_worktree(&[(HOOK, "make fmt\n"), (SETTINGS, "{}\n")]);
    repo.start();
    repo.remove_from_worktree(HOOK);
    repo.write_in_worktree(SETTINGS, "{ }\n");
    repo.write_in_worktree(".mcp.json", "{}\n");
    let report = repo.report();
    assert_eq!(report.state, TrustState::Changed);
    let kinds: Vec<(PathBuf, ChangeKind)> = report
        .changes
        .iter()
        .map(|change| (change.path.clone(), change.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            (PathBuf::from(HOOK), ChangeKind::Removed),
            (PathBuf::from(SETTINGS), ChangeKind::Changed),
            (PathBuf::from(".mcp.json"), ChangeKind::New),
        ]
    );
    assert!(
        report
            .changes
            .iter()
            .all(|change| change.agents == ["Claude Code"])
    );
}
