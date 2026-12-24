use tako_protocol::language_server::{CantEditReason, Fix, FixId, FixKind, SpanEdit, TextSpan};

use super::problems::with_problems_in_two_files;
use super::*;
use crate::ui_tests::editor::menu::right_click_in_the_text;

const FIXES: &str = method::LANGUAGE_SERVER_FIXES;
const MAKE_EDITS: &str = method::LANGUAGE_SERVER_MAKE_EDITS;
const FIX_MENU: &str = "fix-menu";
const TWO_EDITS: &str = "import { sleep, wait } from \"./time\"\n\nawait wait(200)\n";
const REFUSED: &str = "tako didn't apply this fix";

fn edit(line: u32, columns: std::ops::Range<u32>, text: &str) -> SpanEdit {
    let place = |column| TextPlace { line, column };
    SpanEdit {
        span: TextSpan {
            start: place(columns.start),
            end: place(columns.end),
        },
        text: text.to_string(),
    }
}

fn two_edits() -> Vec<SpanEdit> {
    vec![edit(2, 6..11, "wait"), edit(0, 14..14, ", wait")]
}

fn fixes(titles: &[&str]) -> Vec<Fix> {
    let fixes = titles.iter().zip(7..);
    let fixes = fixes.map(|(title, id)| Fix {
        id: FixId(id),
        title: title.to_string(),
        kind: FixKind::QuickFix,
    });
    fixes.collect()
}

impl Repo {
    fn with_two_edits(cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_a_server("typescript", "running", cx);
        repo.harness.takod.set_made_edits(two_edits());
        repo.harness
            .takod
            .set_fixes(fixes(&["Use wait", "Add sleep"]));
        repo.press("down down cmd-right left", cx);
        repo
    }

    fn fixes_shown(&self, cx: &mut TestAppContext) -> Option<Vec<String>> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| editor.fixes_text())
    }

    fn is_one_undo_step(&self, cx: &mut TestAppContext, change: impl FnOnce(&mut TestAppContext)) {
        self.type_text("1", cx);
        let (before, caret) = (self.text(cx).unwrap(), self.caret(cx));
        change(cx);
        let after = TWO_EDITS.replace("200", "2001");
        assert_eq!(self.text(cx).unwrap(), after);
        assert_eq!(self.caret(cx), (caret.0, caret.1 - 1));
        assert!(self.sees("unsaved", cx));
        self.press("cmd-z", cx);
        assert_eq!(self.text(cx).unwrap(), before);
        assert_eq!(self.caret(cx), caret);
        self.press("shift-cmd-z", cx);
        assert_eq!(self.text(cx).unwrap(), after);
    }

    fn refuses(&self, reason: CantEditReason, message: &str) {
        let error = RpcError::cant_make_edit(reason, &self.file(NET), message);
        self.harness.takod.fail_with(MAKE_EDITS, error);
    }

    fn uses(&self, config: &str, cx: &mut TestAppContext) {
        fs::create_dir_all(self.file(".git")).unwrap();
        fs::write(self.file(config), "{}").unwrap();
        cx.run_until_parked();
    }
}

#[gpui::test]
fn format_is_one_undo_step(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    repo.is_one_undo_step(cx, |cx| repo.press_and_wait("shift-alt-f", cx));
    let asked = &repo.sent(MAKE_EDITS)[0];
    assert_eq!(
        asked["action"],
        json!({"format": {"indent": {"spaces": 2}}})
    );
}

#[gpui::test]
fn a_quick_fix_is_one_undo_step(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    repo.is_one_undo_step(cx, |cx| {
        repo.press_and_wait("cmd-.", cx);
        repo.press_and_wait("enter", cx);
    });
    let asked = &repo.sent(MAKE_EDITS)[0];
    assert_eq!(asked["action"], json!({"fix": {"id": 7}}));
}

#[gpui::test]
fn organize_imports_is_one_undo_step(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    repo.is_one_undo_step(cx, |cx| {
        right_click_in_the_text(&repo, cx);
        repo.press("escape", cx);
        repo.press("cmd-down up cmd-right left", cx);
        repo.organize_the_imports(cx);
        let says = "Organized the imports · ⌘Z undoes it";
        assert_eq!(repo.status(cx).as_deref(), Some(says));
    });
    let asked = &repo.sent(MAKE_EDITS)[0];
    assert_eq!(asked["action"], json!("organize_imports"));
}

impl Repo {
    fn organize_the_imports(&self, cx: &mut TestAppContext) {
        self.type_in_the_palette("Organize imports", cx);
        self.press_and_wait("enter", cx);
    }
}

#[gpui::test]
fn organize_imports_says_when_it_changed_nothing(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    repo.harness.takod.set_made_edits(Vec::new());
    repo.organize_the_imports(cx);
    assert_eq!(repo.status(cx).as_deref(), Some("Already organized"));
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(repo.status(cx).as_deref(), Some("No problems"));
    repo.refuses(CantEditReason::Refused, "The file has errors.");
    repo.organize_the_imports(cx);
    let says = "tako can't organize the imports: The file has errors";
    assert_eq!(repo.status(cx).as_deref(), Some(says));
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
}

#[gpui::test]
fn a_slow_format_says_that_it_works(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    let editor = repo.editor(cx);
    let slow = editor.update(cx, |editor, cx| editor.format_slowly(cx));
    cx.executor().advance_clock(Duration::from_millis(999));
    cx.run_until_parked();
    assert_eq!(repo.status(cx).as_deref(), Some("No problems"));
    cx.executor().advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(repo.status(cx).as_deref(), Some("Formatting…"));
    drop(slow);
    repo.press_and_wait("shift-alt-f", cx);
    let says = "Formatted 2 lines · ⌘Z undoes it";
    assert_eq!(repo.status(cx).as_deref(), Some(says));
}

#[gpui::test]
fn the_status_line_says_what_format_did(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    repo.press_and_wait("shift-alt-f", cx);
    let says = "Formatted 2 lines · ⌘Z undoes it";
    assert_eq!(repo.status(cx).as_deref(), Some(says));
    repo.press("cmd-z", cx);
    assert_eq!(repo.status(cx).as_deref(), Some("No problems"));
    repo.harness.takod.set_made_edits(Vec::new());
    repo.press_and_wait("shift-alt-f", cx);
    assert_eq!(repo.status(cx).as_deref(), Some("Already formatted"));
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(repo.status(cx).as_deref(), Some("No problems"));
}

#[gpui::test]
fn a_format_that_fails_says_why_until_you_move(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    repo.refuses(CantEditReason::Refused, "expected “;” on line 3");
    repo.press_and_wait("shift-alt-f", cx);
    let says = "tako can't format net.ts: expected “;” on line 3";
    assert_eq!(repo.status(cx).as_deref(), Some(says));
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
    repo.press("left", cx);
    assert_eq!(repo.status(cx).as_deref(), Some("No problems"));
}

#[gpui::test]
fn a_format_asks_again_once_when_the_file_changed(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    repo.refuses(CantEditReason::Changed, "The file changed in the meantime.");
    repo.press_and_wait("shift-alt-f", cx);
    assert_eq!(repo.sent(MAKE_EDITS).len(), 2);
    let says = "tako can't format net.ts: the file changed in the meantime";
    assert_eq!(repo.status(cx).as_deref(), Some(says));
}

#[gpui::test]
fn the_menu_of_fixes_takes_the_picked_one(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    repo.press_and_wait("cmd-.", cx);
    assert_eq!(repo.fixes_shown(cx).unwrap(), ["> Use wait", "Add sleep"]);
    let caret = json!({"line": 2, "column": 15});
    let asked = &repo.sent(FIXES)[0];
    assert_eq!(asked["span"], json!({"start": caret, "end": caret}));
    repo.press("down", cx);
    assert_eq!(repo.fixes_shown(cx).unwrap(), ["Use wait", "> Add sleep"]);
    repo.press("down up", cx);
    repo.press_and_wait("enter", cx);
    assert_eq!(
        repo.sent(MAKE_EDITS)[0]["action"],
        json!({"fix": {"id": 8}})
    );
    assert_eq!(repo.text(cx).unwrap(), TWO_EDITS);
    assert!(!repo.sees(FIX_MENU, cx));
}

#[gpui::test]
fn a_click_takes_a_fix(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    repo.press_and_wait("cmd-.", cx);
    repo.click("fix-1", cx);
    repo.wait_for_the_answers(cx);
    assert_eq!(
        repo.sent(MAKE_EDITS)[0]["action"],
        json!({"fix": {"id": 8}})
    );
    repo.type_text("7", cx);
    assert!(repo.text(cx).unwrap().contains("wait(2007)"));
}

#[gpui::test]
fn esc_typing_and_your_caret_close_the_menu_of_fixes(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    for leave in ["escape", "x", "left"] {
        repo.press_and_wait("cmd-.", cx);
        assert!(repo.sees(FIX_MENU, cx), "{leave}");
        repo.press_and_wait(leave, cx);
        assert!(!repo.sees(FIX_MENU, cx), "{leave}");
    }
    assert_eq!(repo.sent(MAKE_EDITS), Vec::<Value>::new());
}

#[gpui::test]
fn no_fixes_and_no_server_each_say_so(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.press_and_wait("cmd-.", cx);
    assert_eq!(repo.reason(cx).as_deref(), Some("No quick fixes here"));
    repo.server_is(repo.rust_server("starting"), cx);
    repo.press_and_wait("cmd-.", cx);
    let waits = "rust-analyzer is reading the repo…\nPress ⌘. again when it's done.";
    assert_eq!(repo.reason(cx).as_deref(), Some(waits));
    repo.server_is(repo.rust_server("ask"), cx);
    repo.press_and_wait("cmd-.", cx);
    let none = "No language server is running";
    assert_eq!(repo.reason(cx).as_deref(), Some(none));
}

#[gpui::test]
fn a_slow_server_shows_that_tako_waits(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    repo.press_at_once(&["cmd-."], cx);
    assert_eq!(repo.fixes_shown(cx), None);
    let editor = repo.editor(cx);
    editor.update(cx, |editor, cx| editor.say_that_it_finds_fixes(cx));
    assert_eq!(repo.fixes_shown(cx).unwrap(), ["Finding quick fixes…"]);
    repo.wait_for_the_answers(cx);
    assert_eq!(repo.fixes_shown(cx).unwrap().len(), 2);
}

#[gpui::test]
fn a_fix_that_cant_apply_changes_nothing_and_says_why(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    let changed = "The file changed while the fix was made. Press ⌘. to try again.";
    let outside = "It changes a file outside this worktree.";
    for (reason, message, detail) in [
        (CantEditReason::Changed, "The file changed.", changed),
        (CantEditReason::OutsideWorktree, outside, outside),
    ] {
        repo.refuses(reason, message);
        repo.press_and_wait("cmd-.", cx);
        repo.press_and_wait("enter", cx);
        let shown = format!("{REFUSED}\n{detail}");
        assert_eq!(repo.reason(cx).unwrap(), shown);
        assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
    }
}

#[gpui::test]
fn a_fix_never_changes_a_text_you_typed_in(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    repo.press_and_wait("cmd-.", cx);
    repo.press_at_once(&["enter", "9"], cx);
    repo.wait_for_the_answers(cx);
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT.replace("200", "2009"));
    let changed = "The file changed while the fix was made. Press ⌘. to try again.";
    assert_eq!(repo.reason(cx).unwrap(), format!("{REFUSED}\n{changed}"));
}

#[gpui::test]
fn with_prettier_or_biome_format_changes_nothing(cx: &mut TestAppContext) {
    for (config, name) in [(".prettierrc", "Prettier"), ("biome.json", "Biome")] {
        let repo = Repo::with_two_edits(cx);
        repo.uses(config, cx);
        repo.press_and_wait("shift-alt-f", cx);
        assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
        assert_eq!(repo.sent(MAKE_EDITS), Vec::<Value>::new());
        let says = format!("This repo uses {name}. Format in the terminal.");
        assert_eq!(repo.status(cx).unwrap(), says);
        assert!(repo.sees(BUTTON, cx));
        let why = repo.why_it_waits("Format", cx);
        assert_eq!(why.unwrap(), format!("This repo uses {name}"));
        right_click_in_the_text(&repo, cx);
        assert!(repo.sees("editor-organize-imports", cx));
        assert!(!repo.sees("editor-format", cx));
    }
}

#[gpui::test]
fn a_rust_file_formats_in_a_repo_with_prettier(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.uses(".prettierrc", cx);
    right_click_in_the_text(&repo, cx);
    assert!(!repo.sees("editor-organize-imports", cx));
    repo.click("editor-format", cx);
    repo.wait_for_the_answers(cx);
    let asked = &repo.sent(MAKE_EDITS)[0];
    assert_eq!(
        asked["action"],
        json!({"format": {"indent": {"spaces": 4}}})
    );
}

#[gpui::test]
fn the_problem_card_opens_the_fixes(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.harness.takod.set_fixes(fixes(&["Use wait"]));
    repo.press("f8", cx);
    repo.click("quick-fixes", cx);
    repo.wait_for_the_answers(cx);
    assert!(repo.sees(FIX_MENU, cx));
    assert!(!repo.sees("problem-card", cx));
}

#[gpui::test]
fn the_menu_and_the_palette_open_the_fixes(cx: &mut TestAppContext) {
    let repo = Repo::with_two_edits(cx);
    right_click_in_the_text(&repo, cx);
    repo.click("editor-quick-fixes", cx);
    repo.wait_for_the_answers(cx);
    assert!(repo.sees(FIX_MENU, cx));
    repo.press("escape", cx);
    repo.type_in_the_palette("Quick fixes", cx);
    repo.press_and_wait("enter", cx);
    assert!(repo.sees(FIX_MENU, cx));
}
