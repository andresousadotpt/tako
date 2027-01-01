use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_integration::git::git;
use tako_integration::terminals::wait_until;
use tako_protocol::Client;
use tako_protocol::learning_session::{LearningSuggestParams, Suggestion, WhySuggested};
use tako_protocol::note::NoteId;
use tako_protocol::types::{ClientKind, SessionId, SessionOpenParams};
use tako_testkit::TempHome;

const NOTE: &str = "why-it-retries";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn lines(events: &[Value]) -> String {
    events.iter().map(|event| format!("{event}\n")).collect()
}

fn skip(debt: &str, files: &[&str], concepts: &[&str], day: u32) -> Value {
    json!({
        "at": format!("2026-12-{day}T10:00:00Z"),
        "kind": "skipped",
        "question": "guess",
        "debt": debt,
        "files": files,
        "concepts": concepts,
    })
}

fn rows(app: &Client, session: &SessionId, path: Option<&str>) -> Vec<Suggestion> {
    let params = LearningSuggestParams {
        session: session.clone(),
        path: path.map(str::to_string),
    };
    app.suggest_learning(&params).unwrap().rows
}

fn names(rows: &[Suggestion]) -> Vec<&str> {
    rows.iter().map(|row| row.topic.name.as_str()).collect()
}

#[test]
fn the_pick_shows_what_is_in_head_and_forgets_a_line_you_dismiss() {
    let home = TempHome::new();
    let repo = tempfile::tempdir().unwrap();
    let folder = repo.path();
    git(folder, &["init", "--quiet"]);
    write(&folder.join("cache.ts"), "save()\n");
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--quiet", "--message", "add a cache"]);
    write(&folder.join("unmerged.ts"), "send()\n");

    let no_repo = lines(&[skip("no-repo", &[], &["OAuth"], 20)]);
    write(&home.path().join("learner/events.jsonl"), &no_repo);
    write(
        &home.path().join("notes").join(format!("{NOTE}.md")),
        "Why it retries\n",
    );

    let takod = TestTakod::start_in(home, |_| ());
    let in_a_folder = |folders| SessionOpenParams {
        folders,
        model: None,
        new: true,
    };
    let opened = |folders| {
        let opens = takod.connect_as(ClientKind::Cli);
        opens
            .open_session_with(&in_a_folder(folders))
            .unwrap()
            .session
    };
    let session = opened(vec![folder.to_path_buf()]);
    let with_no_folder = opened(Vec::new());
    let app = takod.connect_as(ClientKind::App);
    assert!(rows(&app, &session, None).is_empty());

    let repo = app.list_repos().unwrap().repos.remove(0).repo;
    let home = takod.home();
    let skips = [
        skip("unmerged", &["unmerged.ts"], &[], 20),
        skip("cache", &["cache.ts"], &[], 21),
    ];
    write(
        &home.join("repos").join(&repo.0).join("events.jsonl"),
        &lines(&skips),
    );
    let unclear = json!([{ "note": NOTE, "repo": repo.0, "at": "2026-12-29T10:04:00Z" }]);
    write(&home.join("learner/unclear.json"), &unclear.to_string());

    wait_until("takod reads the skips", || {
        rows(&app, &session, None).len() > 1
    });
    let suggested = rows(&app, &session, None);
    assert_eq!(names(&suggested), ["Why it retries", "cache.ts"]);
    assert!(matches!(&suggested[1].why, WhySuggested::Skipped { debt, .. } if debt == "cache"));
    assert_eq!(names(&rows(&app, &session, Some("cache.ts"))), ["cache.ts"]);

    app.dismiss_learning(&NoteId(NOTE.to_string())).unwrap();
    assert_eq!(names(&rows(&app, &session, None)), ["cache.ts"]);

    assert_eq!(names(&rows(&app, &with_no_folder, None)), ["OAuth"]);
}
