use tako_protocol::arm::{ArmId, NewWorktreeUpdate};
use tako_protocol::pull_request::{DeleteWorktreeParams, KeepWorktreeParams, OpenedPullRequest};
use tako_protocol::session::{ConfirmedWorktree, SessionDeleteParams, UncommittedWorktree};
use tako_protocol::terminal::{GridSize, TerminalOpenParams, TerminalStart};
use tako_protocol::worktree::{Watching, Worktree};

use super::watching::{GH_ETAG, MERGED_AT, both_are_watched, is_merged_on_the_host, wait_until};
use super::*;

const NEXT_TURN: &str = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true } }\n    - expect: session/load\n    - expect: session/prompt\n    - write: { path: later.rs, text: \"two\\n\" }\n    - end_turn\n";

fn api_is_merged(setup: &Setup) {
    is_merged_on_the_host(&setup.gh, "gh", GH_ETAG);
}

fn is_empty(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_none())
}

fn wait_until_removed(repo: &Repo) {
    wait_until("the worktree is removed", || is_empty(&repo.worktree));
}

fn left_worktree(setup: &Setup) -> UncommittedWorktree {
    wait_until("tako leaves the worktree", || {
        !setup.get().left_worktrees.is_empty()
    });
    setup.get().left_worktrees.remove(0)
}

fn worktree_of(setup: &Setup, repo: &Repo) -> Worktree {
    let watched = setup.viewer.watch_worktrees(Some(setup.session())).unwrap();
    let mut worktrees = watched.worktrees.into_iter();
    worktrees
        .find(|worktree| worktree.worktree == repo.worktree)
        .unwrap()
}

fn branches(repo: &Repo) -> String {
    git(
        &repo.path(),
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    )
}

fn hidden_references(repo: &Repo) -> usize {
    let list = ["for-each-ref", "--format=%(refname)", "refs/tako/merged"];
    git(&repo.path(), &list).lines().count()
}

fn the_host_deletes_the_merged_branch(repo: &Repo) {
    let on_the_host = format!("refs/remotes/origin/{}", repo.branch);
    git(&repo.path(), &["update-ref", "-d", &on_the_host]);
}

#[test]
fn a_merge_removes_the_worktree_and_the_diff_still_shows_the_change() {
    let setup = both_are_watched();
    let before = worktree_of(&setup, &setup.api);
    let diff_before = setup
        .viewer
        .file_diff(&setup.arms.session, &setup.api.worktree, "client.rs")
        .unwrap();
    api_is_merged(&setup);
    wait_until_removed(&setup.api);
    wait_until("the branch is gone", || branches(&setup.api) == "main");
    the_host_deletes_the_merged_branch(&setup.api);
    git(&setup.api.path(), &["gc", "-q", "--prune=now"]);
    let after = worktree_of(&setup, &setup.api);
    assert_eq!(after.watching, Watching::Merged);
    assert_eq!((after.head, after.base), (before.head, before.base));
    let paths = |worktree: &[tako_protocol::worktree::ChangedFile]| -> Vec<_> {
        let files = worktree.iter();
        files
            .map(|file| (file.path.clone(), file.added, file.removed))
            .collect()
    };
    assert_eq!(paths(&after.files), paths(&before.files));
    let diff = setup
        .viewer
        .file_diff(&setup.arms.session, &setup.api.worktree, "client.rs")
        .unwrap();
    assert_eq!(diff.patch, diff_before.patch);
    assert!(setup.web.worktree.join("client.rs").exists());
}

#[test]
fn work_that_isnt_committed_stays_until_you_delete_it() {
    let setup = both_are_watched();
    fs::write(setup.api.worktree.join("client.rs"), "one\ntwo\n").unwrap();
    api_is_merged(&setup);
    let left = left_worktree(&setup);
    assert_eq!(left.files, ["client.rs"]);
    let delete = |revision| {
        setup.viewer.delete_worktree(&DeleteWorktreeParams {
            session: setup.session().clone(),
            discard: ConfirmedWorktree {
                worktree: left.worktree.clone(),
                revision,
            },
        })
    };
    assert!(delete(left.revision + 1).is_err());
    assert!(setup.api.worktree.join("client.rs").exists());
    assert_eq!(delete(left.revision).unwrap().left_worktrees, []);
    assert!(is_empty(&setup.api.worktree));
}

#[test]
fn a_worktree_with_an_open_shell_stays() {
    let setup = both_are_watched();
    let shell = setup.viewer.open_terminal(&TerminalOpenParams {
        session: setup.session().clone(),
        size: GridSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        },
        start: TerminalStart::Shell {
            folder: setup.api.worktree.clone(),
        },
    });
    let shell = shell.unwrap().terminal;
    api_is_merged(&setup);
    wait_until("the draft knows about the merge", || {
        setup.row(&setup.api).ended == Some(PullRequestEnd::Merged)
    });
    std::thread::sleep(Duration::from_secs(1));
    assert!(setup.api.worktree.join("client.rs").exists());
    setup.viewer.close_terminal(&shell).unwrap();
    wait_until_removed(&setup.api);
}

#[test]
fn a_worktree_with_an_env_file_stays_and_you_can_keep_it() {
    let setup = both_are_watched();
    let exclude = setup.api.path().join(".git/info/exclude");
    fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    fs::write(exclude, ".env\n").unwrap();
    fs::write(setup.api.worktree.join(".env"), "PORT=3000\n").unwrap();
    api_is_merged(&setup);
    let left = left_worktree(&setup);
    assert_eq!((left.files.len(), left.ignored), (0, vec![".env".into()]));
    let kept = setup.viewer.keep_worktree(&KeepWorktreeParams {
        session: setup.session().clone(),
        worktree: setup.api.worktree.clone(),
    });
    assert_eq!(kept.unwrap().left_worktrees, []);
    assert!(setup.api.worktree.join(".env").exists());
}

#[test]
fn commits_the_pull_request_doesnt_have_keep_the_worktree() {
    let setup = both_are_watched();
    fs::write(setup.api.worktree.join("later.rs"), "two\n").unwrap();
    git(&setup.api.worktree, &["add", "--all"]);
    git(&setup.api.worktree, &["commit", "-q", "-m", "Later"]);
    api_is_merged(&setup);
    wait_until("the draft knows about the merge", || {
        setup.row(&setup.api).ended == Some(PullRequestEnd::Merged)
    });
    std::thread::sleep(Duration::from_secs(1));
    assert!(setup.api.worktree.join("later.rs").exists());
    assert_eq!(setup.row(&setup.api).new_commits, 1);
}

#[test]
fn a_new_prompt_after_a_merge_starts_from_the_newest_base_branch() {
    let setup = both_are_watched();
    let merged = worktree_of(&setup, &setup.api);
    api_is_merged(&setup);
    wait_until_removed(&setup.api);
    let main = Repo {
        branch: "main".to_string(),
        folder: tempfile::tempdir().unwrap(),
        remote: tempfile::tempdir().unwrap(),
        worktree: PathBuf::new(),
    };
    let other = main.folder.path();
    let remote = setup.api.remote.path().to_string_lossy().into_owned();
    git(other, &["clone", "-q", "-b", "main", &remote, "."]);
    fs::write(other.join("theirs.txt"), "theirs\n").unwrap();
    git(other, &["add", "--all"]);
    git(other, &["commit", "-q", "-m", "Theirs"]);
    git(other, &["push", "-q", "origin", "HEAD:main"]);

    let script = tako_integration::arms::script_path(setup.arms.takod.home(), "writer");
    fs::write(script, NEXT_TURN).unwrap();
    let arm = merged.arms[0].clone();
    setup.viewer.prompt_arm(&arm, "Also retry deletes").unwrap();
    let _: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &arm);
    let after = worktree_of(&setup, &setup.api);
    assert_eq!(after.branch.as_deref(), Some("tako/retry/writer-1-2"));
    assert_eq!(after.base, git(other, &["rev-parse", "HEAD"]));
    let changed: Vec<&str> = after.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(changed, ["later.rs"]);
    assert!(setup.api.worktree.join("theirs.txt").exists());
    assert_eq!(hidden_references(&setup.api), 2);
    assert_eq!(new_worktree_below_your_prompt(&setup, &arm), Some(true));
}

fn new_worktree_below_your_prompt(setup: &Setup, arm: &ArmId) -> Option<bool> {
    let updates = setup.viewer.arm_history(arm).unwrap().updates;
    let yours = |update: &serde_json::Value| update["content"]["text"] == "Also retry deletes";
    let below = updates.iter().rposition(yours)? + 1;
    let line = NewWorktreeUpdate::of(updates.get(below)?)?;
    assert_eq!(line.repo.0, "github.com/acme/api");
    assert_eq!(line.base, "main");
    Some(line.is_newest)
}

#[test]
fn with_no_remote_to_ask_the_arm_starts_from_the_base_on_your_mac() {
    let setup = both_are_watched();
    let arm = worktree_of(&setup, &setup.api).arms[0].clone();
    api_is_merged(&setup);
    wait_until_removed(&setup.api);
    let unreachable = "/no/such/ssh";
    git(
        &setup.api.path(),
        &["config", "core.sshCommand", unreachable],
    );
    let script = tako_integration::arms::script_path(setup.arms.takod.home(), "writer");
    fs::write(script, NEXT_TURN).unwrap();
    setup.viewer.prompt_arm(&arm, "Also retry deletes").unwrap();
    let _: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(new_worktree_below_your_prompt(&setup, &arm), Some(false));
}

const OPENS_ONLY: &str = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true } }\n    - expect: session/load\n";

#[test]
fn opening_the_old_thread_makes_no_new_worktree() {
    let setup = both_are_watched();
    let arm = worktree_of(&setup, &setup.api).arms[0].clone();
    api_is_merged(&setup);
    wait_until_removed(&setup.api);
    fs::remove_dir(&setup.api.worktree).unwrap();
    let script = tako_integration::arms::script_path(setup.arms.takod.home(), "writer");
    fs::write(script, OPENS_ONLY).unwrap();
    assert!(!setup.viewer.arm_history(&arm).unwrap().lost);
    let after = worktree_of(&setup, &setup.api);
    assert_eq!(after.watching, Watching::Merged);
    assert_eq!(after.files.len(), 1);
    assert!(is_empty(&setup.api.worktree));
    assert_eq!(branches(&setup.api), "main");
}

#[test]
fn deleting_the_session_forgets_the_merged_commits() {
    let setup = both_are_watched();
    api_is_merged(&setup);
    wait_until_removed(&setup.api);
    assert_eq!(hidden_references(&setup.api), 2);
    let deleted = setup.viewer.delete_session(&SessionDeleteParams {
        session: setup.session().clone(),
        discard: Vec::new(),
        delete_anyway: Vec::new(),
        end_terminals: Vec::new(),
    });
    deleted.unwrap();
    assert_eq!(hidden_references(&setup.api), 0);
    assert!(!setup.api.worktree.exists());
}

#[test]
fn a_merged_pull_request_stays_in_its_repos_log_when_you_delete_the_session() {
    let setup = both_are_watched();
    api_is_merged(&setup);
    wait_until_removed(&setup.api);
    let opened = setup.get().pull_requests;
    let is_api = |one: &&OpenedPullRequest| one.worktree == setup.api.worktree;
    let merged = opened.iter().find(is_api).unwrap();
    let deleted = setup.viewer.delete_session(&SessionDeleteParams {
        session: setup.session().clone(),
        discard: Vec::new(),
        delete_anyway: Vec::new(),
        end_terminals: Vec::new(),
    });
    deleted.unwrap();
    let repo = setup.arms.takod.home().join("repos").join(&merged.repo.0);
    let line = format!("{{\"at\":\"{MERGED_AT}\",\"url\":\"{}\"}}\n", merged.url);
    assert_eq!(fs::read_to_string(repo.join("merged.jsonl")).unwrap(), line);
}
