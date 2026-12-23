use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::git::{git, new_repo};
use tako_integration::{TestTakod, WAIT};
use tako_protocol::file::{FileFindParams, FileFindResult, FoundFile};
use tako_protocol::storage::RepoId;
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::{CallError, Client, code};

const POLL: Duration = Duration::from_millis(20);

fn write(folder: &Path, files: &[&str]) {
    for file in files {
        let path = folder.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
}

fn open(client: &Client, folders: &[&Path]) -> SessionId {
    let folders = folders.iter().map(PathBuf::from).collect();
    client.open_session(folders).unwrap().session
}

fn find(
    client: &Client,
    session: &SessionId,
    query: &str,
    limit: Option<usize>,
) -> Result<FileFindResult, CallError> {
    client.find_files(&FileFindParams {
        session: session.clone(),
        query: query.to_string(),
        limit,
    })
}

fn paths(found: &FileFindResult) -> Vec<&str> {
    let paths = found.files.iter().map(|file| file.path.to_str().unwrap());
    paths.collect()
}

#[test]
fn finds_files_but_none_that_are_hidden_ignored_or_behind_a_link() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), &["env-secret.txt"]);
    let repo = new_repo();
    write(
        repo.path(),
        &["src/env.ts", ".env", "build/env.js", ".github/env.yml"],
    );
    fs::write(repo.path().join(".gitignore"), "build/\n").unwrap();
    symlink(outside.path(), repo.path().join("env-link")).unwrap();
    let session = open(&client, &[repo.path()]);
    let found = find(&client, &session, "env", None).unwrap();
    assert_eq!(paths(&found), ["src/env.ts"]);
    assert_eq!(found.files[0].folder, repo.path());
    assert!(found.failed.is_empty() && found.cut_short.is_empty());
}

#[test]
fn searches_every_folder_and_names_the_one_it_cant_read() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let api = tempfile::tempdir().unwrap();
    let web = tempfile::tempdir().unwrap();
    let gone = tempfile::tempdir().unwrap();
    write(api.path(), &["src/client.ts"]);
    write(web.path(), &["src/client.test.ts"]);
    let gone_folder = gone.path().to_path_buf();
    let session = open(&client, &[api.path(), &gone_folder, web.path()]);
    drop(gone);
    let found = find(&client, &session, "client", None).unwrap();
    let found_in = |folder: &Path, path: &str| FoundFile {
        folder: folder.to_path_buf(),
        path: PathBuf::from(path),
        repo: None,
    };
    assert_eq!(
        found.files,
        [
            found_in(api.path(), "src/client.ts"),
            found_in(web.path(), "src/client.test.ts"),
        ]
    );
    assert_eq!(found.failed, [gone_folder]);
}

#[test]
fn says_which_repo_a_file_is_in() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let repo = new_repo();
    let origin = "git@github.com:acme/api.git";
    git(repo.path(), &["remote", "add", "origin", origin]);
    write(repo.path(), &["src/client.ts"]);
    let session = open(&client, &[repo.path()]);
    let expected = Some(RepoId("github.com/acme/api".to_string()));
    let started = Instant::now();
    loop {
        let found = find(&client, &session, "client", None).unwrap();
        if found.files[0].repo == expected {
            return;
        }
        assert!(started.elapsed() < WAIT, "file.find gives {found:?}");
        thread::sleep(POLL);
    }
}

#[test]
fn gives_10_files_and_at_most_50() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let folder = tempfile::tempdir().unwrap();
    let files: Vec<String> = (0..60).map(|index| format!("note-{index}.md")).collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    write(folder.path(), &files);
    let session = open(&client, &[folder.path()]);
    for (limit, expected) in [(None, 10), (Some(3), 3), (Some(1_000), 50)] {
        let found = find(&client, &session, "note", limit).unwrap();
        assert_eq!(found.files.len(), expected);
    }
}

#[test]
fn a_session_takod_doesnt_know_has_no_files() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let unknown = SessionId("404".to_string());
    let Err(CallError::Rpc(error)) = find(&client, &unknown, "client", None) else {
        panic!("file.find took an unknown session");
    };
    assert_eq!(error.code, code::NOT_FOUND);
}
