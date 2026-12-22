use gpui::size;

use super::*;

fn resize(harness: &Harness, width: f32, cx: &mut TestAppContext) {
    let window = harness.window(cx).into();
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(width), px(780.)));
    cx.run_until_parked();
}

fn open_at(width: f32, takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let harness = open(takod, cx);
    resize(&harness, width, cx);
    harness
}

fn one_file() -> Arc<FakeTakod> {
    let takod = takod_with(&[worktree(API, "writer", &[change("a.ts", 300)])]);
    takod.set_diff(Path::new(API), "a.ts", diff(300, 1));
    takod
}

#[gpui::test]
fn a_narrow_window_shows_one_tab_at_a_time_and_the_thread_first(cx: &mut TestAppContext) {
    let harness = open_at(1_179., one_file(), cx);
    assert!(harness.is_on_screen("composer-input", cx));
    assert!(!harness.is_on_screen("file-/w/api/a.ts", cx));
    let thread = bounds(&harness, "thread-tab", cx);
    let diff = bounds(&harness, "diff-tab", cx);
    let files = bounds(&harness, "files-tab", cx);
    assert!(thread.right() < diff.left() && diff.right() < files.left());

    harness.click("diff-tab", cx);
    assert!(harness.is_on_screen("file-/w/api/a.ts", cx));
    assert!(!harness.is_on_screen("composer-input", cx));

    harness.click("files-tab", cx);
    assert!(harness.is_on_screen("file-row-/w/api/a.ts", cx));
    assert!(!harness.is_on_screen("composer-input", cx));
    harness.click("file-row-/w/api/a.ts", cx);
    assert!(harness.is_on_screen("file-/w/api/a.ts", cx));

    harness.click("thread-tab", cx);
    assert!(harness.is_on_screen("composer-input", cx));
}

#[gpui::test]
fn a_wide_window_shows_the_thread_next_to_the_diff(cx: &mut TestAppContext) {
    let harness = open_at(1_180., one_file(), cx);
    assert!(harness.is_on_screen("composer-input", cx));
    assert!(harness.is_on_screen("file-/w/api/a.ts", cx));
    assert!(!harness.is_on_screen("thread-tab", cx));
}

fn is_one_row_away(before: &(String, usize), now: &(String, usize)) -> bool {
    before.0 == now.0 && before.1.abs_diff(now.1) <= 1
}

#[gpui::test]
fn you_keep_your_place_in_the_diff_when_the_window_changes(cx: &mut TestAppContext) {
    let harness = open_at(1_400., one_file(), cx);
    scroll(&harness, -2000., cx);
    let place = top_line(&harness, cx);
    resize(&harness, 900., cx);
    assert!(harness.is_on_screen("composer-input", cx));
    harness.click("diff-tab", cx);
    assert!(is_one_row_away(&place, &top_line(&harness, cx)));
    resize(&harness, 1_400., cx);
    assert!(harness.is_on_screen("composer-input", cx));
    assert!(is_one_row_away(&place, &top_line(&harness, cx)));
}

#[gpui::test]
fn the_thread_stays_in_the_middle(cx: &mut TestAppContext) {
    let harness = open_at(900., one_file(), cx);
    let view = bounds(&harness, "session-view", cx);
    let composer = bounds(&harness, "composer-input", cx);
    assert!(composer.size.width < px(600.));
    let off_center = composer.center().x - view.center().x;
    assert!(off_center.abs() < px(1.), "{off_center}");
}

#[gpui::test]
fn a_narrow_session_with_no_changes_has_no_tabs(cx: &mut TestAppContext) {
    let harness = open_at(900., takod_with(&[worktree(API, "writer", &[])]), cx);
    assert!(harness.is_on_screen("composer-input", cx));
    assert!(!harness.is_on_screen("thread-tab", cx));
}

#[gpui::test]
fn another_session_starts_with_its_thread(cx: &mut TestAppContext) {
    let harness = open_at(900., one_file(), cx);
    harness.click("diff-tab", cx);
    harness.click("new-session", cx);
    harness.click("session-api", cx);
    assert!(harness.is_on_screen("composer-input", cx));
}

#[gpui::test]
fn folder_chips_show_only_their_badge(cx: &mut TestAppContext) {
    let harness = open_at(1_180., one_file(), cx);
    let wide = bounds(&harness, "folder-api", cx);
    resize(&harness, 1_179., cx);
    let narrow = bounds(&harness, "folder-api", cx);
    assert!(wide.size.width > px(30.));
    assert_eq!(narrow.size.width, px(24.));
}
