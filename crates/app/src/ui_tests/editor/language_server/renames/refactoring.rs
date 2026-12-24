use tako_protocol::language_server::{Fix, FixId, FixKind};

use super::*;

const EXTRACT: &str = "Extract into variable";
const FIX_MENU: &str = "fix-menu";

fn fix(id: u64, kind: FixKind, title: &str) -> Fix {
    Fix {
        id: FixId(id),
        title: title.to_string(),
        kind,
    }
}

fn inserts(line: u32, column: u32, text: &str) -> SpanEdit {
    let at = TextPlace { line, column };
    SpanEdit {
        span: TextSpan { start: at, end: at },
        text: text.to_string(),
    }
}

impl Repo {
    fn with_refactorings(cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_a_server("rust", "running", cx);
        fs::write(repo.file(POLL), POLL_TEXT).unwrap();
        repo.harness.takod.set_fixes(vec![
            fix(1, FixKind::Refactoring, EXTRACT),
            fix(2, FixKind::QuickFix, "Insert “;”"),
            fix(3, FixKind::Refactoring, "Extract into function"),
        ]);
        repo
    }

    fn picks(&self, keys: &str, cx: &mut TestAppContext) {
        self.press_and_wait("cmd-.", cx);
        assert!(self.sees(FIX_MENU, cx));
        self.press_and_wait(keys, cx);
    }
}

#[gpui::test]
fn quick_fixes_come_first_and_the_arrows_go_through_both_groups(cx: &mut TestAppContext) {
    let repo = Repo::with_refactorings(cx);
    repo.picks("down", cx);
    let editor = repo.editor(cx);
    let shown = cx.read_entity(&editor, |editor, _| editor.fixes_text());
    let expected = [
        "Insert “;”",
        "> Extract into variable",
        "Extract into function",
    ];
    assert_eq!(shown.unwrap(), expected);
    repo.answers_with(Vec::new());
    repo.press_and_wait("enter", cx);
    let asked = &repo.sent(MAKE_EDITS)[0];
    assert_eq!(asked["action"], json!({"fix": {"id": 1}}));
}

#[gpui::test]
fn a_new_name_from_a_refactoring_opens_the_field(cx: &mut TestAppContext) {
    let repo = Repo::with_refactorings(cx);
    let at = |column| TextPlace { line: 1, column };
    let new_name = TextSpan {
        start: at(4),
        end: at(12),
    };
    let set = EditSet {
        files: vec![FileEdits {
            path: repo.file(RETRY),
            base: EditBase::Version(repo.version_in_takod(RETRY)),
            rename_from: None,
            edits: vec![inserts(1, 0, "let var_name = 1;\n")],
        }],
        new_name: Some(new_name),
    };
    repo.harness.takod.set_edit_set(Some(set));
    repo.picks("down enter", cx);
    let field = "var_name\n↵ rename · esc keep this name";
    assert_eq!(repo.field(cx).as_deref(), Some(field));
    let says = "Extracted into variable · ⌘Z undoes it";
    assert_eq!(repo.status(cx).as_deref(), Some(says));
    let extracted = repo.text(cx).unwrap();
    assert!(extracted.contains("let var_name = 1;\n"));
    repo.press("escape", cx);
    assert!(!repo.sees(FIELD, cx));
    assert_eq!(repo.text(cx).unwrap(), extracted);
    repo.press("cmd-z", cx);
    assert_eq!(repo.text(cx).unwrap(), RETRY_TEXT);
}

#[gpui::test]
fn a_new_name_from_a_refactoring_can_change(cx: &mut TestAppContext) {
    let repo = Repo::with_refactorings(cx);
    let at = |column| TextPlace { line: 1, column };
    let new_name = TextSpan {
        start: at(4),
        end: at(12),
    };
    let edits = |version, edits| FileEdits {
        path: repo.file(RETRY),
        base: EditBase::Version(version),
        rename_from: None,
        edits,
    };
    let version = repo.version_in_takod(RETRY);
    let extract = edits(version, vec![inserts(1, 0, "let var_name = 1;\n")]);
    repo.harness.takod.set_edit_set(Some(EditSet {
        files: vec![extract],
        new_name: Some(new_name),
    }));
    repo.picks("down enter", cx);
    let renames = SpanEdit {
        span: new_name,
        text: "wait".to_string(),
    };
    repo.answers_with(vec![edits(repo.version_in_takod(RETRY), vec![renames])]);
    repo.type_text("wait", cx);
    repo.press_and_wait("enter", cx);
    let asked = repo.sent(MAKE_EDITS);
    let rename = json!({"rename": {"at": {"line": 1, "column": 4}, "name": "wait"}});
    assert_eq!(asked[1]["action"], rename);
    assert!(repo.text(cx).unwrap().contains("let wait = 1;\n"));
}

#[gpui::test]
fn a_fix_that_changes_another_file_shows_the_preview(cx: &mut TestAppContext) {
    let repo = Repo::with_refactorings(cx);
    let mut poll = repo.rename_edits(POLL, cx);
    poll.edits.truncate(1);
    repo.answers_with(vec![poll]);
    repo.picks("enter", cx);
    let preview = repo.preview(cx).unwrap();
    assert!(
        preview.starts_with("Insert “;”  1 file\nlib/poll.ts\n"),
        "{preview}"
    );
    assert_eq!(repo.on_disk(POLL), POLL_TEXT);
    repo.press("cmd-enter", cx);
    let changed = POLL_TEXT.replacen("sleep", "pause", 1);
    assert_eq!(repo.on_disk(POLL), changed);
    assert_eq!(repo.status(cx).as_deref(), Some("Changed 1 file"));
    repo.click(BUTTON, cx);
    assert_eq!(repo.on_disk(POLL), POLL_TEXT);
}

#[gpui::test]
fn a_fix_that_is_made_again_is_found_again_by_its_title(cx: &mut TestAppContext) {
    let repo = Repo::with_refactorings(cx);
    repo.answers_with(vec![repo.rename_edits(POLL, cx)]);
    repo.picks("enter", cx);
    let theirs = format!("{POLL_TEXT}sleep(6)\n");
    fs::write(repo.file(POLL), &theirs).unwrap();
    let again = vec![fix(9, FixKind::QuickFix, "Insert “;”")];
    repo.harness.takod.set_fixes(again);
    repo.answers_with(vec![repo.rename_edits(POLL, cx)]);
    repo.press_and_wait("cmd-enter", cx);
    let last = &repo.sent(MAKE_EDITS)[1];
    assert_eq!(last["action"], json!({"fix": {"id": 9}}));
    let head = repo.head_of_the_preview(cx);
    assert_eq!(head[1], "poll.ts changed. Look again.");
}

#[gpui::test]
fn typescript_says_that_it_has_no_refactorings(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.press("shift-cmd-right", cx);
    repo.press_and_wait("cmd-.", cx);
    let says = "No quick fixes here\nTypeScript has no refactorings. An arm can do them.";
    assert_eq!(repo.reason(cx).as_deref(), Some(says));
}
