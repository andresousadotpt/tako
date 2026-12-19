use std::path::Path;
use std::process::Command;

use tako_integration::TestTakod;
use tako_protocol::storage::RepoId;
use tako_protocol::types::ClientKind;
use tako_protocol::{CallError, code};

fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args([
            "-c",
            "user.name=Example",
            "-c",
            "user.email=example@example.com",
        ])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("can't run git");
    assert!(output.status.success(), "git {args:?} failed");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn new_repo() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    git(folder.path(), &["init", "--quiet"]);
    folder
}

fn commit(folder: &Path) -> String {
    git(
        folder,
        &["commit", "--quiet", "--allow-empty", "-m", "first"],
    );
    git(folder, &["rev-parse", "HEAD"])
}

fn identify(takod: &TestTakod, folder: &Path) -> Option<String> {
    let client = takod.connect_as(ClientKind::Test);
    let result = client.identify_repo(folder.to_path_buf()).unwrap();
    result.repo.map(|RepoId(id)| id)
}

#[test]
fn a_repo_is_known_by_its_origin() {
    let takod = TestTakod::start();
    let repo = new_repo();
    git(
        repo.path(),
        &["remote", "add", "upstream", "git@github.com:acme/api.git"],
    );
    git(
        repo.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/Example/API.git",
        ],
    );
    assert_eq!(
        identify(&takod, repo.path()).as_deref(),
        Some("github.com/example/api")
    );
}

#[test]
fn two_clones_of_one_repo_get_one_id() {
    let takod = TestTakod::start();
    let ssh = new_repo();
    let https = new_repo();
    git(
        ssh.path(),
        &["remote", "add", "origin", "git@github.com:acme/api.git"],
    );
    git(
        https.path(),
        &["remote", "add", "origin", "https://github.com/acme/api"],
    );
    assert_eq!(identify(&takod, ssh.path()), identify(&takod, https.path()));
}

#[test]
fn insteadof_rewrites_apply() {
    let takod = TestTakod::start();
    let repo = new_repo();
    git(
        repo.path(),
        &["config", "url.git@gitlab.com:.insteadOf", "work:"],
    );
    git(
        repo.path(),
        &["remote", "add", "origin", "work:group/sub/api.git"],
    );
    assert_eq!(
        identify(&takod, repo.path()).as_deref(),
        Some("gitlab.com/group/sub/api")
    );
}

#[test]
fn a_repo_with_no_remote_uses_its_first_commit() {
    let takod = TestTakod::start();
    let repo = new_repo();
    let first = commit(repo.path());
    commit(repo.path());
    assert_eq!(
        identify(&takod, repo.path()),
        Some(format!("local/{first}"))
    );
}

#[test]
fn a_local_path_remote_uses_the_first_commit() {
    let takod = TestTakod::start();
    let repo = new_repo();
    let first = commit(repo.path());
    git(
        repo.path(),
        &["remote", "add", "origin", "/srv/git/api.git"],
    );
    assert_eq!(
        identify(&takod, repo.path()),
        Some(format!("local/{first}"))
    );
}

#[test]
fn a_repo_with_no_commit_is_not_a_repo_yet() {
    let takod = TestTakod::start();
    let repo = new_repo();
    assert_eq!(identify(&takod, repo.path()), None);
}

#[test]
fn a_plain_folder_is_not_a_repo() {
    let takod = TestTakod::start();
    let folder = tempfile::tempdir().unwrap();
    assert_eq!(identify(&takod, folder.path()), None);
}

#[test]
fn a_missing_folder_is_a_bad_folder() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let missing = takod.home().join("apii");
    let Err(CallError::Rpc(error)) = client.identify_repo(missing) else {
        panic!("repo.identify took a missing folder");
    };
    assert_eq!(error.code, code::BAD_FOLDER);
}
