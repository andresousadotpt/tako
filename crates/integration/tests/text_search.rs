use std::fs::{self, File};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::{TestTakod, WAIT, next_notification_named};
use tako_protocol::file::{FileSearchTextParams, FileWithText, TextFound, TextSearchId};
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::{CallError, Client, code, method};

const MANY_FILES: usize = 3_000;
const POLL: Duration = Duration::from_millis(10);
const LONGER_THAN_A_SEARCH_TAKES: Duration = Duration::from_millis(1500);

fn open(client: &Client, folders: &[&Path]) -> SessionId {
    let folders = folders.iter().map(PathBuf::from).collect();
    client.open_session(folders).unwrap().session
}

fn text(session: &SessionId, query: &str) -> FileSearchTextParams {
    FileSearchTextParams {
        session: session.clone(),
        query: query.to_string(),
        skip: Vec::new(),
        case: false,
        word: false,
        pattern: false,
        limit: None,
    }
}

fn next_found(client: &Client) -> TextFound {
    let told = next_notification_named(client, method::FILE_TEXT_FOUND);
    serde_json::from_value(told.params.unwrap()).unwrap()
}

fn everything_found(client: &Client, search: TextSearchId) -> (Vec<FileWithText>, TextFound) {
    let started = Instant::now();
    let mut files = Vec::new();
    while started.elapsed() < WAIT {
        let mut found = next_found(client);
        if found.search == search {
            files.append(&mut found.files);
            if found.done {
                return (files, found);
            }
        }
    }
    panic!("the search doesn't end");
}

fn write_many(folder: &Path) {
    for index in 0..MANY_FILES {
        fs::write(folder.join(format!("{index:04}.txt")), "one\nretry\n").unwrap();
    }
}

#[test]
fn searches_every_folder_and_names_the_one_it_cant_read() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let api = tempfile::tempdir().unwrap();
    let web = tempfile::tempdir().unwrap();
    let gone = tempfile::tempdir().unwrap();
    fs::write(api.path().join("net.ts"), "one\n  Retry it\n").unwrap();
    fs::write(web.path().join("app.ts"), "retry\n").unwrap();
    fs::write(web.path().join("yours.ts"), "retry\n").unwrap();
    let gone_folder = gone.path().to_path_buf();
    let session = open(&client, &[api.path(), &gone_folder, web.path()]);
    drop(gone);
    let yours = web.path().canonicalize().unwrap().join("yours.ts");
    let params = FileSearchTextParams {
        skip: vec![yours],
        ..text(&session, "retry")
    };
    let search = client.search_text(&params).unwrap().search;
    let (files, last) = everything_found(&client, search);
    let found: Vec<(&Path, &str, usize)> = files
        .iter()
        .map(|file| {
            let path = file.path.to_str().unwrap();
            (file.folder.as_path(), path, file.matches.len())
        })
        .collect();
    let expected = [
        (api.path(), "net.ts", 1),
        (web.path(), "app.ts", 1),
        (web.path(), "yours.ts", 0),
    ];
    assert_eq!(found, expected);
    let line = &files[0].matches[0];
    assert_eq!((line.at.line, line.at.column), (1, 2));
    assert_eq!(line.text, "Retry it");
    assert!(!last.cut_short);
}

fn pipe_at(path: &Path) {
    let made = Command::new("/usr/bin/mkfifo").arg(path).status();
    assert!(made.unwrap().success());
}

fn hold_what_reads(pipe: &Path) -> File {
    let started = Instant::now();
    loop {
        let opened = File::options()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(pipe);
        match opened {
            Ok(held) => return held,
            Err(error) => assert_eq!(error.raw_os_error(), Some(libc::ENXIO), "{error}"),
        }
        assert!(started.elapsed() < WAIT, "nothing reads the pipe");
        thread::sleep(POLL);
    }
}

fn searches_that_end(client: &Client, awaited: TextSearchId) -> Vec<TextSearchId> {
    let mut ended = Vec::new();
    loop {
        let limit = if ended.contains(&awaited) {
            LONGER_THAN_A_SEARCH_TAKES
        } else {
            WAIT
        };
        let Ok(told) = client.notifications().recv_timeout(limit) else {
            return ended;
        };
        if told.method == method::FILE_TEXT_FOUND {
            let found: TextFound = serde_json::from_value(told.params.unwrap()).unwrap();
            ended.extend(found.done.then_some(found.search));
        }
    }
}

#[test]
fn a_new_search_cancels_the_old_one() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("net.ts"), "retry\n").unwrap();
    let session = open(&client, &[folder.path()]);
    let ignored = folder.path().join(".gitignore");
    pipe_at(&ignored);
    let first = client.search_text(&text(&session, "retry")).unwrap().search;
    let held = hold_what_reads(&ignored);
    fs::remove_file(&ignored).unwrap();
    let second = client.search_text(&text(&session, "retry")).unwrap().search;
    assert_ne!(first, second);
    drop(held);
    assert_eq!(searches_that_end(&client, second), [second]);
}

#[test]
fn each_client_has_its_own_search() {
    let takod = TestTakod::start();
    let one = takod.connect_as(ClientKind::Test);
    let other = takod.connect_as(ClientKind::Test);
    let folder = tempfile::tempdir().unwrap();
    write_many(folder.path());
    let session = open(&one, &[folder.path()]);
    let first = one.search_text(&text(&session, "retry")).unwrap().search;
    let second = other.search_text(&text(&session, "one")).unwrap().search;
    let (files, last) = everything_found(&one, first);
    let lines: usize = files.iter().map(|file| file.matches.len()).sum();
    assert_eq!((lines, last.cut_short), (1_000, true));
    let (files, _) = everything_found(&other, second);
    assert!(files.iter().all(|file| file.matches[0].text == "one"));
}

#[test]
fn a_wrong_pattern_and_an_unknown_session_are_errors() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let folder = tempfile::tempdir().unwrap();
    let session = open(&client, &[folder.path()]);
    let wrong = FileSearchTextParams {
        pattern: true,
        ..text(&session, "retry(")
    };
    let refused = |params: &FileSearchTextParams| match client.search_text(params) {
        Err(CallError::Rpc(error)) => error,
        other => panic!("takod answered {other:?}"),
    };
    let error = refused(&wrong);
    assert_eq!(error.code, code::INVALID_PARAMS);
    let why = "The pattern is wrong at character 6: “(” has no “)”.";
    assert_eq!(error.message, why);
    let unknown = SessionId("404".to_string());
    assert_eq!(refused(&text(&unknown, "retry")).code, code::NOT_FOUND);
}
