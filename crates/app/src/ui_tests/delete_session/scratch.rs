mod save_as;

use tako_protocol::session::ScratchFiles;

use super::*;
use crate::delete_session::question::QuestionKind;

const SCRATCH: &str = "/Users/example/.tako/scratch/api";

fn start_in_a_scratch_folder(cx: &mut TestAppContext) -> Harness {
    let harness = start(cx);
    let mut info = info("running", false);
    info["scratch"] = json!(SCRATCH);
    harness.takod.set_reply(method::SESSION_GET, info);
    harness
}

fn would_lose_two_files(takod: &FakeTakod) {
    let lost = UncommittedChangesData {
        worktrees: Vec::new(),
        gone: Vec::new(),
        scratch: Some(ScratchFiles {
            folder: PathBuf::from(SCRATCH),
            revision: 9,
            files: vec!["btree.rs".to_string(), "notes.md".to_string()],
            more_files: 0,
        }),
    };
    takod.fail_with(method::SESSION_DELETE, RpcError::uncommitted_changes(lost));
}

#[gpui::test]
fn a_scratch_folder_with_files_asks_and_confirms_what_you_saw(cx: &mut TestAppContext) {
    let harness = start_in_a_scratch_folder(cx);
    would_lose_two_files(&harness.takod);
    harness.delete_from_the_menu(cx);
    let question = harness.question(cx).unwrap();
    assert_eq!(question.kind, QuestionKind::LoseScratchFiles);
    assert_eq!(question.detail, "btree.rs, notes.md");
    assert!(harness.is_on_screen("scratch-files", cx));

    deletes(&harness, json!([]));
    harness.click("delete-session-confirm", cx);
    let confirmed = json!([{"worktree": SCRATCH, "revision": 9}]);
    assert_eq!(
        harness.deletes_sent().last(),
        Some(&sent(confirmed, json!([])))
    );
    assert!(!harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn cancel_keeps_the_scratch_files(cx: &mut TestAppContext) {
    let harness = start_in_a_scratch_folder(cx);
    would_lose_two_files(&harness.takod);
    harness.delete_from_the_menu(cx);
    let asked = harness.deletes_sent().len();
    harness.click("delete-session-keep", cx);
    assert!(!harness.is_on_screen("delete-session-question", cx));
    assert_eq!(harness.deletes_sent().len(), asked);
    assert!(harness.is_on_screen("session-api", cx));
}
