use std::env;

use tako_protocol::arm::{FOLDER_ADDED, SAVED_AS_A_FOLDER};
use tako_protocol::session::{ScratchFiles, UncommittedChangesData};

use super::delete_session::{Shown, preview_beside};
use super::right_pane::{DIFF, FILES, Look, patch, preview_pane};
use super::*;
use crate::side_pane::Tab;

const FOLDER_ID: &str = "folder/7c1d0aa";
const SCREEN: &str = "211-no-folder";
const MOCKUP: &str = "ship-a-feature/211-no-folder.png";
const ASKED: &str = "How do B-trees work?";
const BTREE: &str = "btree.rs";
const NOTES: &str = "notes.md";
const CANT_SAVE_THERE: &str = "~/code/btree isn't empty. Pick another place.";

type StartTakod = fn() -> Arc<FakeTakod>;

fn scratch() -> PathBuf {
    sample_folder(".tako/scratch/session")
}

fn learner(in_turn: bool) -> Value {
    let mut arm = sample_arm("writer-1", "claude-code", in_turn);
    arm["repo"] = json!(FOLDER_ID);
    arm["worktree"] = json!(null);
    arm["branch"] = json!(null);
    arm["your_folder"] = json!(scratch());
    arm["mode"]["mode"] = json!("accept_edits");
    arm
}

fn new_files() -> Value {
    let files = [(BTREE, 38), (NOTES, 4)];
    let files = files.iter().map(|(path, lines)| {
        json!({
            "path": path,
            "old_path": null,
            "status": "added",
            "added": lines,
            "removed": 0,
            "uncommitted": true,
            "revision": 1,
        })
    });
    files.collect()
}

fn changed_scratch(files: &Value, can_redo: bool) -> Value {
    json!({
        "worktree": scratch(),
        "session": SAMPLE_SESSION,
        "repo": FOLDER_ID,
        "arms": ["writer-1"],
        "branch": null,
        "since": {
            "arm": "writer-1",
            "at": jiff::Timestamp::now().to_string(),
            "started_again": false,
        },
        "can_redo": can_redo,
        "base": "a",
        "head": "a",
        "files": files,
        "more_files": 0,
        "revision": 1,
        "watching": "events",
        "read_at": "2026-12-25T14:04:00Z",
    })
}

fn added(lines: &[String]) -> tako_protocol::diff::FileDiff {
    let count = lines.len();
    let lines: String = lines.iter().map(|line| format!("+{line}\n")).collect();
    patch(&format!("@@ -0,0 +1,{count} @@\n{lines}"))
}

fn takod_with(files: &Value, can_redo: bool, in_turn: bool, folders: &[PathBuf]) -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": folders,
            "scratch": scratch(),
            "repos": [{"repo": FOLDER_ID, "folder": scratch()}],
            "mode": "accept_edits",
            "model": null,
            "arms": [learner(in_turn)],
        }),
    );
    takod.set_sessions(vec![
        SessionSummary {
            title: SessionTitle {
                yours: None,
                given: Some(GivenTitle {
                    text: ASKED.to_string(),
                    from: TitleFrom::Prompt,
                }),
            },
            folders: folders.to_vec(),
            scratch: Some(scratch()),
            ..sample_summary(SAMPLE_SESSION, &[], SessionState::Running)
        },
        sample_summary("users", &["api"], SessionState::Done),
    ]);
    takod.set_reply(
        method::WORKTREE_WATCH,
        json!({"worktrees": [changed_scratch(files, can_redo)]}),
    );
    let code: Vec<String> = (1..=38).map(|line| format!("let node = {line};")).collect();
    let notes: Vec<String> = (1..=4).map(|line| format!("- Note {line}")).collect();
    takod.set_diff(&scratch(), BTREE, added(&code));
    takod.set_diff(&scratch(), NOTES, added(&notes));
    let lines = json!([
        {
            "sessionUpdate": "user_message_chunk",
            "content": {
                "type": "text",
                "text": "How do B-trees work? Teach me with a small example.",
            },
        },
        {
            "sessionUpdate": "agent_message_chunk",
            "content": {
                "type": "text",
                "text": "A B-tree keeps many sorted keys in each node, so it stays shallow.",
            },
        },
    ]);
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": lines, "lost": false}),
    );
    takod
}

fn before_the_first_change() -> Arc<FakeTakod> {
    takod_with(&json!([]), false, true, &[scratch()])
}

fn after_two_files() -> Arc<FakeTakod> {
    takod_with(&new_files(), false, false, &[scratch()])
}

fn after_undo() -> Arc<FakeTakod> {
    takod_with(&json!([]), true, false, &[scratch()])
}

fn with_a_folder_of_yours() -> Arc<FakeTakod> {
    let sync = sample_folder("sync-service");
    let takod = takod_with(&new_files(), false, false, &[scratch(), sync.clone()]);
    let lines = json!([
        {
            "sessionUpdate": "user_message_chunk",
            "content": {"type": "text", "text": ASKED},
        },
        {"sessionUpdate": FOLDER_ADDED, "folder": sync},
    ]);
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": lines, "lost": false}),
    );
    takod
}

fn while_an_arm_works() -> Arc<FakeTakod> {
    takod_with(&new_files(), false, true, &[scratch()])
}

fn saved_as_a_folder() -> Arc<FakeTakod> {
    let btree = env::home_dir().expect("no home folder").join("code/btree");
    let takod = after_two_files();
    let mut arm = learner(false);
    arm["your_folder"] = json!(btree);
    arm["mode"]["mode"] = json!("ask");
    let info = json!({
        "session": SAMPLE_SESSION,
        "folders": [btree],
        "scratch": null,
        "repos": [{"repo": FOLDER_ID, "folder": btree}],
        "mode": "ask",
        "model": null,
        "arms": [arm],
    });
    takod.set_reply(method::SESSION_GET, info);
    takod.set_reply(
        method::REPO_LIST,
        json!({"repos": [{"repo": FOLDER_ID, "folders": [btree]}]}),
    );
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": []}));
    takod.set_reply(method::REPO_BRANCH, json!({"branch": null}));
    let lines = json!([
        {
            "sessionUpdate": "user_message_chunk",
            "content": {"type": "text", "text": ASKED},
        },
        {"sessionUpdate": SAVED_AS_A_FOLDER, "folder": btree},
    ]);
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": lines, "lost": false}),
    );
    takod
}

fn loses_two_files() -> Arc<FakeTakod> {
    let takod = after_two_files();
    let lost = UncommittedChangesData {
        worktrees: Vec::new(),
        gone: Vec::new(),
        scratch: Some(ScratchFiles {
            folder: scratch(),
            revision: 1,
            files: vec![BTREE.to_string(), NOTES.to_string()],
            more_files: 0,
        }),
    };
    takod.fail_with(method::SESSION_DELETE, RpcError::uncommitted_changes(lost));
    takod
}

fn no_session_yet() -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_sessions(Vec::new());
    takod.set_reply(method::REPO_LIST, json!({"repos": []}));
    takod
}

fn no_session_and_one_repo() -> Arc<FakeTakod> {
    let takod = no_session_yet();
    let sync = sample_folder("sync-service");
    let today = jiff::Timestamp::now().as_second();
    takod.set_reply(
        method::REPO_LIST,
        json!({
            "repos": [{"repo": "github.com/acme/sync-service", "folders": [sync.clone()]}],
            "last_used": {sync.display().to_string(): today},
        }),
    );
    takod
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_folder_new_session_screens() {
    let composer = Screen {
        takod: no_session_yet,
        typed: "How do B-trees work? Teach me with a small example.",
        ..Screen::of(Selection::Home)
    };
    preview_screen("211-composer", MOCKUP, composer);
    let menu = Screen {
        takod: no_session_and_one_repo,
        folder_menu: Some(&[]),
        ..Screen::of(Selection::Home)
    };
    preview_screen("211-folder-menu", MOCKUP, menu);
    let next_to_yours = Screen {
        folder_menu: Some(&[]),
        ..Screen::of(Selection::Home)
    };
    preview_screen("211-folder-menu-with-yours", MOCKUP, next_to_yours);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_folder_palette_screens() {
    let palette = Screen {
        takod: no_session_and_one_repo,
        palette: Some("how do B-trees work"),
        ..Screen::of(Selection::Home)
    };
    let folders = Screen {
        palette_state: PaletteState::ListsFolders(""),
        ..palette.clone()
    };
    preview_screen("211-palette", MOCKUP, palette);
    preview_screen("211-palette-folders", MOCKUP, folders);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_folder_session_screens() {
    let terminal = Look {
        tab: Some(Tab::Terminal),
        ..DIFF
    };
    let not_saved = Look {
        cant_save: Some(CANT_SAVE_THERE),
        ..FILES
    };
    let panes: [(&str, StartTakod, Look); 10] = [
        ("211-before-the-first-change", before_the_first_change, DIFF),
        ("211-no-files-yet", before_the_first_change, FILES),
        ("211-terminal", before_the_first_change, terminal),
        ("211-diff", after_two_files, DIFF),
        ("211-files", after_two_files, FILES),
        ("211-after-undo", after_undo, DIFF),
        ("211-a-folder-of-yours", with_a_folder_of_yours, FILES),
        ("211-save-waits", while_an_arm_works, FILES),
        ("211-not-saved", after_two_files, not_saved),
        ("211-saved", saved_as_a_folder, DIFF),
    ];
    for (name, takod, look) in panes {
        preview_pane(name, SCREEN, takod, look);
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_folder_delete_screen() {
    preview_beside(
        "211-delete-session",
        MOCKUP,
        loses_two_files,
        Shown::AfterDelete,
    );
    preview_beside(
        "211-delete-session-not-saved",
        MOCKUP,
        loses_two_files,
        Shown::AfterAFailedSave(CANT_SAVE_THERE),
    );
}
