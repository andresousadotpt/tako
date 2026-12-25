use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tako_integration::git::{git, new_repo};
use tako_integration::{TestTakod, WAIT};
use tako_protocol::storage::{ListedRepo, RepoId};
use tako_protocol::types::ClientKind;
use tako_protocol::{CallError, Client, code};
use tako_testkit::TempHome;

const POLL: Duration = Duration::from_millis(20);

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

fn branch(takod: &TestTakod, folder: &Path) -> Option<String> {
    let client = takod.connect_as(ClientKind::Test);
    client.repo_branch(folder.to_path_buf()).unwrap().branch
}

#[test]
fn the_branch_of_a_repo_is_the_one_checked_out() {
    let takod = TestTakod::start();
    let repo = new_repo();
    assert_eq!(branch(&takod, repo.path()).as_deref(), Some("main"));
    commit(repo.path());
    git(repo.path(), &["switch", "--quiet", "-c", "fix/login"]);
    assert_eq!(branch(&takod, repo.path()).as_deref(), Some("fix/login"));
}

#[test]
fn a_folder_on_no_branch_has_none() {
    let takod = TestTakod::start();
    let repo = new_repo();
    commit(repo.path());
    git(repo.path(), &["switch", "--quiet", "--detach"]);
    assert_eq!(branch(&takod, repo.path()), None);
    let folder = tempfile::tempdir().unwrap();
    assert_eq!(branch(&takod, folder.path()), None);
}

#[test]
fn a_missing_folder_has_no_branch_to_read() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let Err(CallError::Rpc(error)) = client.repo_branch(takod.home().join("apii")) else {
        panic!("repo.branch took a missing folder");
    };
    assert_eq!(error.code, code::BAD_FOLDER);
}

fn repo_with_origin(origin: &str) -> tempfile::TempDir {
    let repo = new_repo();
    git(repo.path(), &["remote", "add", "origin", origin]);
    repo
}

fn api_clone() -> tempfile::TempDir {
    repo_with_origin("git@github.com:acme/api.git")
}

fn wait_for_repos(client: &Client, expected: &[ListedRepo]) {
    let started = Instant::now();
    loop {
        let repos = client.list_repos().unwrap().repos;
        if repos == expected {
            return;
        }
        assert!(started.elapsed() < WAIT, "repo.list gives {repos:?}");
        thread::sleep(POLL);
    }
}

fn wait_for_a_folder_id(client: &Client) -> String {
    let started = Instant::now();
    loop {
        let repos = client.list_repos().unwrap().repos;
        if let Some(listed) = repos.iter().find(|listed| listed.repo.is_a_folder()) {
            return listed.repo.0.clone();
        }
        assert!(started.elapsed() < WAIT, "repo.list gives {repos:?}");
        thread::sleep(POLL);
    }
}

fn listed(repo: &str, folders: &[&Path]) -> ListedRepo {
    ListedRepo {
        repo: RepoId(repo.to_string()),
        folders: folders.iter().map(PathBuf::from).collect(),
    }
}

#[test]
fn lists_the_repos_and_plain_folders_of_every_session_newest_first() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let first = api_clone();
    let second = api_clone();
    let web = repo_with_origin("git@github.com:acme/web.git");
    let notes = tempfile::tempdir().unwrap();
    assert!(client.list_repos().unwrap().repos.is_empty());

    client
        .open_session(vec![first.path().to_path_buf()])
        .unwrap();
    client.open_session(vec![web.path().to_path_buf()]).unwrap();
    client
        .open_session(vec![
            notes.path().to_path_buf(),
            second.path().to_path_buf(),
        ])
        .unwrap();
    let plain = wait_for_a_folder_id(&client);
    wait_for_repos(
        &client,
        &[
            listed(&plain, &[notes.path()]),
            listed("github.com/acme/api", &[second.path(), first.path()]),
            listed("github.com/acme/web", &[web.path()]),
        ],
    );
}

#[test]
fn says_when_you_last_used_each_folder_also_outside_a_repo() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let api = api_clone();
    let notes = tempfile::tempdir().unwrap();
    let folders = vec![api.path().to_path_buf(), notes.path().to_path_buf()];
    let before = seconds_now();
    client.open_session(folders.clone()).unwrap();
    let last_used = client.list_repos().unwrap().last_used;
    assert_eq!(last_used.len(), folders.len());
    for folder in folders {
        assert!((before..=seconds_now()).contains(&last_used[&folder]));
    }
}

fn seconds_now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_secs()
}

#[test]
fn lists_two_folders_of_one_repo_in_one_session() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let first = api_clone();
    let second = api_clone();
    let folders = vec![first.path().to_path_buf(), second.path().to_path_buf()];
    client.open_session(folders).unwrap();
    wait_for_repos(
        &client,
        &[listed(
            "github.com/acme/api",
            &[first.path(), second.path()],
        )],
    );
}

#[test]
fn lists_the_repos_after_a_restart_with_the_cache_deleted() {
    let home = Arc::new(TempHome::new());
    let cache = tempfile::tempdir().unwrap();
    let cache_folder = cache.path().join("tako");
    let start = || {
        let cache = cache_folder.clone();
        TestTakod::start_shared(Arc::clone(&home), move |config| config.cache = cache)
    };
    let api = api_clone();
    let expected = [listed("github.com/acme/api", &[api.path()])];

    let takod = start();
    let client = takod.connect_as(ClientKind::Test);
    client.open_session(vec![api.path().to_path_buf()]).unwrap();
    wait_for_repos(&client, &expected);
    drop(client);
    drop(takod);
    fs::remove_dir_all(&cache_folder).unwrap();

    let takod = start();
    let client = takod.connect_as(ClientKind::Test);
    assert_eq!(client.list_repos().unwrap().repos, expected);
}
