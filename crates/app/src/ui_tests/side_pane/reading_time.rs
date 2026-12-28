use super::*;

const A_SECOND: Duration = Duration::from_secs(1);

fn wait(seconds: usize, cx: &mut TestAppContext) {
    for _ in 0..seconds {
        cx.executor().advance_clock(A_SECOND);
        cx.run_until_parked();
    }
}

fn paths_you_read(harness: &Harness) -> Vec<String> {
    let sent = harness.takod.sent(method::LEARNER_READ);
    let mut paths: Vec<String> = sent
        .iter()
        .map(|read| read["path"].as_str().unwrap().to_string())
        .collect();
    paths.sort();
    paths
}

fn open_with(files: &[(&'static str, u32)], cx: &mut TestAppContext) -> Harness {
    let changes: Vec<Change> = files
        .iter()
        .map(|(path, lines)| change(path, *lines))
        .collect();
    let takod = takod_with(&[worktree(API, "reader", &changes)]);
    for (path, lines) in files {
        takod.set_diff(Path::new(API), path, diff(*lines, 1));
    }
    open(takod, cx)
}

#[gpui::test]
fn a_diff_counts_as_read_after_its_time_on_screen(cx: &mut TestAppContext) {
    let harness = open_with(&[("a.ts", 2), ("b.ts", 24)], cx);
    wait(2, cx);
    assert!(paths_you_read(&harness).is_empty());
    wait(2, cx);
    assert_eq!(paths_you_read(&harness), ["a.ts"]);
    wait(30, cx);
    assert_eq!(paths_you_read(&harness), ["a.ts", "b.ts"]);
    let read = &harness.takod.sent(method::LEARNER_READ)[0];
    assert_eq!(read["session"], "api");
    assert_eq!(read["repo"], "github.com/acme/api");
}

#[gpui::test]
fn a_file_below_the_screen_isnt_read_until_you_scroll_to_it(cx: &mut TestAppContext) {
    let harness = open_with(&[("a.ts", 400), ("b.ts", 2)], cx);
    wait(40, cx);
    assert_eq!(paths_you_read(&harness), ["a.ts"]);
    story(&harness, cx).update(cx, |story, cx| {
        story.scroll_to(Path::new(API), "b.ts", None, cx);
    });
    wait(5, cx);
    assert_eq!(paths_you_read(&harness), ["a.ts", "b.ts"]);
}

#[gpui::test]
fn another_tab_stops_the_clock(cx: &mut TestAppContext) {
    let harness = open_with(&[("a.ts", 2)], cx);
    harness.click("files-tab", cx);
    wait(10, cx);
    assert!(paths_you_read(&harness).is_empty());
    harness.click("diff-tab", cx);
    wait(5, cx);
    assert_eq!(paths_you_read(&harness), ["a.ts"]);
}

#[gpui::test]
fn a_window_behind_another_one_stops_the_clock(cx: &mut TestAppContext) {
    let harness = open_with(&[("a.ts", 2)], cx);
    let window = harness.window(cx);
    VisualTestContext::from_window(window.into(), cx).deactivate_window();
    wait(10, cx);
    assert!(paths_you_read(&harness).is_empty());
}
