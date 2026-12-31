use std::fs;
use std::path::Path;

use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, rpc_error, write_agents};
use tako_integration::git::repo_with_readme;
use tako_integration::notes::{BROKEN, Notes, YOURS, wait_for};
use tako_protocol::arm::{ArmId, ArmTurnEnded};
use tako_protocol::note::{
    CodeToLink, DeletedNote, NoteCreateParams, NoteFindLinksParams, NoteId, NoteLinkParams,
    NoteLinks, NoteListParams, NoteSaveAnswerParams, WrittenBy,
};
use tako_protocol::storage::RepoId;
use tako_protocol::{Client, code, method};
use tako_testkit::{TempHome, sample};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SYNC: &str = "github.com/example/sync-service";

fn listed(app: &Client) -> Vec<String> {
    let notes = app.list_notes(&NoteListParams::default()).unwrap().notes;
    notes.into_iter().map(|note| note.note.0).collect()
}

fn until_listed(app: &Client, expected: &[&str]) {
    wait_for("the list", || (listed(app) == expected).then_some(()));
}

fn new_note(app: &Client, text: &str) -> tako_protocol::note::Note {
    app.create_note(&NoteCreateParams {
        text: text.to_string(),
        repo: Some(RepoId(SYNC.to_string())),
    })
    .unwrap()
}

fn version_of(path: &Path) -> String {
    blake3::hash(&fs::read(path).unwrap()).to_string()
}

#[test]
fn a_new_note_is_yours_and_comes_in_the_list() {
    let notes = Notes::new(&[]);
    let (_takod, app) = notes.start();
    let note = new_note(&app, "# Staging key\n\nIt works only on Fridays.\n");
    assert_eq!(note.title, "Staging key");
    assert_eq!(note.first_words, "It works only on Fridays.");
    assert_eq!(note.by, Some(WrittenBy::You));
    assert_eq!(note.repo, Some(RepoId(SYNC.to_string())));
    assert!(note.note.0.ends_with("-staging-key-it-works-only-on"));
    let text = fs::read_to_string(&note.path).unwrap();
    assert!(text.ends_with("---\n\n# Staging key\n\nIt works only on Fridays.\n"));
    until_listed(&app, &[&note.note.0]);
    let from_the_index = app.get_note(&note.note).unwrap();
    assert_eq!(from_the_index, note);
}

#[test]
fn a_note_without_text_or_over_a_mebibyte_is_refused() {
    let notes = Notes::new(&[]);
    let (_takod, app) = notes.start();
    for text in [" \n".to_string(), "a".repeat(1024 * 1024 + 1)] {
        let params = NoteCreateParams { text, repo: None };
        let error = rpc_error(app.create_note(&params));
        assert_eq!(error.code, code::INVALID_PARAMS);
    }
    assert_eq!(listed(&app), Vec::<String>::new());
}

#[test]
fn the_file_name_never_has_a_secret_and_your_text_keeps_it() {
    let notes = Notes::new(&[]);
    let (_takod, app) = notes.start();
    let token = sample::github_token();
    let note = new_note(&app, &format!("{token} opens staging"));
    let secret_part = token.to_lowercase();
    let secret_part = secret_part.split('_').next_back().unwrap();
    assert!(!note.note.0.contains(secret_part), "{}", note.note.0);
    assert!(fs::read_to_string(&note.path).unwrap().contains(&token));
}

#[test]
fn a_link_is_written_and_refused_after_a_hand_edit() {
    let notes = Notes::new(&[("keys.md", YOURS), ("half.md", BROKEN)]);
    let (_takod, app) = notes.start();
    let path = notes.path("keys.md");
    let links = NoteLinks {
        repo: Some(RepoId(SYNC.to_string())),
        code: vec!["src/routes/".to_string()],
        concepts: vec!["idempotency".to_string(), "OAuth".to_string()],
    };
    let mut params = NoteLinkParams {
        note: NoteId("keys".to_string()),
        version: version_of(&path),
        links: links.clone(),
    };
    let linked = app.link_note(&params).unwrap();
    assert_eq!((linked.code, linked.concepts), (links.code, links.concepts));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("session: add-retry\n"), "{text}");

    let refused = rpc_error(app.link_note(&params));
    assert_eq!(refused.message, "the file changed");
    assert_eq!(fs::read_to_string(&path).unwrap(), text);

    params.note = NoteId("half".to_string());
    params.version = version_of(&notes.path("half.md"));
    let broken = rpc_error(app.link_note(&params));
    assert_eq!(broken.code, code::INVALID_REQUEST);
    assert_eq!(fs::read_to_string(notes.path("half.md")).unwrap(), BROKEN);
}

#[test]
fn a_deleted_note_leaves_the_list_and_comes_back() {
    let notes = Notes::new(&[("work/keys.md", YOURS)]);
    let (_takod, app) = notes.start();
    let keys = NoteId("work/keys".to_string());
    let deleted = app.delete_note(&keys).unwrap();
    assert!(deleted.deleted.ends_with("/work/keys.md"));
    assert!(!notes.path("work/keys.md").exists());
    until_listed(&app, &[]);
    let again = rpc_error(app.delete_note(&keys));
    assert_eq!(again.code, code::NOT_FOUND);

    let back = app.restore_note(&deleted).unwrap();
    assert_eq!((back.note, back.title.as_str()), (keys, "Idempotency keys"));
    until_listed(&app, &["work/keys"]);
    let outside = DeletedNote {
        deleted: "2026-12-29/../../../settings.md".to_string(),
    };
    assert_eq!(rpc_error(app.restore_note(&outside)).code, code::NOT_FOUND);
}

#[test]
fn old_deleted_notes_go_when_takod_starts() {
    let old = ".trash/2020-01-02/keys.md";
    let notes = Notes::new(&[(old, YOURS)]);
    let (_takod, _app) = notes.start();
    let path = notes.path(old);
    wait_for("the clean-up", || (!path.exists()).then_some(()));
}

struct Said {
    arms: Arms,
    arm: ArmId,
    _repo: tempfile::TempDir,
}

fn after_a_turn(home: TempHome, step: &str) -> Said {
    let script = format!(
        "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n{step}    - end_turn\n"
    );
    let agent = FakeAgent {
        name: "fake",
        script: &script,
        extra: "",
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let takod = TestTakod::start_in(home, |config| config.shipped_agents = Vec::new());
    let repo = repo_with_readme("# api\n");
    fs::create_dir_all(repo.path().join("src/routes")).unwrap();
    fs::write(repo.path().join("src/routes/sync.ts"), "").unwrap();
    let arms = Arms::open(takod, &[repo.path()]);
    let arm = arms.start("fake", "Why does a retry need a key?");
    arms.next_of::<ArmTurnEnded>(method::ARM_TURN_ENDED, &arm);
    Said {
        arms,
        arm,
        _repo: repo,
    }
}

#[test]
fn the_last_answer_is_saved_by_tako_without_its_secrets() {
    let token = sample::github_token();
    let step = format!("    - text: \"So the server sees a repeat. {token}\"\n");
    let said = after_a_turn(TempHome::new(), &step);
    let params = NoteSaveAnswerParams {
        session: said.arms.session.clone(),
        arm: said.arm.clone(),
    };
    let note = said.arms.app.save_answer(&params).unwrap();
    assert_eq!(note.by, Some(WrittenBy::Tako));
    assert_eq!(note.name.as_deref(), Some(said.arm.0.as_str()));
    assert_eq!(note.session.as_ref(), Some(&said.arms.session));
    assert!(note.repo.is_some());
    let text = fs::read_to_string(&note.path).unwrap();
    assert!(text.contains("So the server sees a repeat."), "{text}");
    assert!(!text.contains(&token), "{text}");
}

#[test]
fn an_arm_that_said_nothing_has_no_answer_to_save() {
    let said = after_a_turn(TempHome::new(), "");
    let params = NoteSaveAnswerParams {
        session: said.arms.session.clone(),
        arm: said.arm.clone(),
    };
    let error = rpc_error(said.arms.app.save_answer(&params));
    assert_eq!(error.message, "There's no answer to save yet.");
}

#[test]
fn the_link_menu_offers_repos_then_the_code_of_one() {
    let home = TempHome::new();
    let concepts = r#"{"concepts":[{"name":"idempotency","about":"Doing it twice"}]}"#;
    fs::create_dir_all(home.path().join("learner")).unwrap();
    fs::write(home.path().join("learner/concepts.json"), concepts).unwrap();
    let said = after_a_turn(home, "");
    let find = |query: &str, repo: Option<RepoId>| {
        let query = query.to_string();
        let params = NoteFindLinksParams { query, repo };
        said.arms.app.find_note_links(&params).unwrap()
    };
    let found = find("", None);
    assert_eq!((found.repos.len(), found.code.len()), (1, 0));
    assert_eq!(found.concepts, ["idempotency"]);
    let repo = found.repos[0].clone();
    let src = CodeToLink::Folder {
        path: "src/".to_string(),
    };
    let found = find("", Some(repo.clone()));
    assert_eq!((found.repos.len(), found.code), (0, vec![src]));
    let found = find("sync", Some(repo));
    let sync = CodeToLink::File {
        path: "src/routes/sync.ts".to_string(),
    };
    assert_eq!(found.code, [sync]);
    assert!(found.concepts.is_empty());
}
