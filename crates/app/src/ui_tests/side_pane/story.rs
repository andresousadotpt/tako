use super::*;

const WHY: &str = "Add retry.\nDon't send a write twice.";

fn takod_at_rest(worktrees: &[Value]) -> Arc<FakeTakod> {
    let takod = takod_with(worktrees);
    takod.set_reply(
        method::SESSION_GET,
        api_session(vec![
            listed_arm("reader", "claude-code", false),
            listed_arm("writer", "claude-code", false),
        ]),
    );
    takod
}

fn entry(folder: &str, what: Option<&str>, paths: &[&str]) -> Value {
    json!({
        "repo": format!("github.com/acme{}", folder.strip_prefix("/w").unwrap()),
        "worktree": folder,
        "what": what,
        "paths": paths,
    })
}

fn told(main: &[Value], side_effects: &[Value], revision: u64) -> Value {
    json!({
        "why": [{"text": WHY, "repo": null, "from": "prompt"}],
        "main": main,
        "side_effects": side_effects,
        "revision": revision,
    })
}

fn with_diffs(takod: &FakeTakod, folder: &str, files: &[(&str, u32)]) {
    for (path, lines) in files {
        takod.set_diff(Path::new(folder), path, diff(*lines, 1));
    }
}

fn a_change_with_side_effects() -> Arc<FakeTakod> {
    let files = [change("a.test.ts", 9), change("b.ts", 2), change("c.ts", 3)];
    let takod = takod_at_rest(&[
        worktree(API, "reader", &files),
        worktree(WEB, "writer", &[change("a.ts", 4)]),
    ]);
    with_diffs(&takod, API, &[("a.test.ts", 9), ("b.ts", 2), ("c.ts", 3)]);
    with_diffs(&takod, WEB, &[("a.ts", 4)]);
    let story = told(
        &[entry(WEB, None, &["a.ts"]), entry(API, None, &["b.ts"])],
        &[
            entry(API, Some("One new test"), &["a.test.ts"]),
            entry(API, None, &["c.ts"]),
        ],
        5,
    );
    takod.set_reply(method::STORY_GET, story);
    takod
}

fn rows(harness: &Harness, cx: &mut TestAppContext) -> Vec<String> {
    let story = story(harness, cx);
    cx.read_entity(&story, |story, _| {
        story.rows().map(ToString::to_string).collect()
    })
}

fn story_changed(harness: &Harness, revision: u64, cx: &mut TestAppContext) {
    let changed = json!({"session": "api", "revision": revision});
    harness
        .takod
        .notify_app(method::STORY_CHANGED, Some(changed));
    cx.run_until_parked();
}

fn arm_turn(harness: &Harness, method: &'static str, cx: &mut TestAppContext) {
    let params = json!({"arm": "writer", "stop_reason": "end_turn"});
    harness.takod.notify_app(method, Some(params));
    cx.run_until_parked();
}

const TEST_ROW: &str = "side-effect:/w/api/a.test.ts";
const C_ROW: &str = "row:/w/api/c.ts";

#[gpui::test]
fn the_story_shows_when_no_arm_works(cx: &mut TestAppContext) {
    let harness = open(a_change_with_side_effects(), cx);
    assert_eq!(
        rows(&harness, cx),
        [
            "why",
            "heading:MainChange",
            "row:/w/web/a.ts",
            "row:/w/api/b.ts",
            "heading:SideEffects",
            TEST_ROW,
            C_ROW,
        ]
    );
    assert_eq!(harness.calls_to(method::STORY_GET), 1);
    assert_eq!(shown_counts(&harness, cx), "+18 −4");
}

const LONG_WHY: &str = "Writes fail on flaky Wi-Fi, and people press Save again, so the server gets the same write twice. Try 3 times and wait longer each time.";

fn a_story_with_whys(whys: &Value) -> Arc<FakeTakod> {
    let takod = a_change_with_side_effects();
    let mut story = told(&[entry(API, None, &["b.ts"])], &[], 1);
    story["why"] = whys.clone();
    takod.set_reply(method::STORY_GET, story);
    takod
}

fn why(repo: &str, text: &str, from: &str) -> Value {
    json!({"text": text, "repo": format!("github.com/acme/{repo}"), "from": from})
}

fn is_shown(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) -> bool {
    VisualTestContext::from_window(harness.window(cx).into(), cx)
        .debug_bounds(selector)
        .is_some()
}

#[gpui::test]
fn only_a_why_from_your_prompt_has_a_mark(cx: &mut TestAppContext) {
    let whys = json!([
        why("api", LONG_WHY, "writer"),
        why("web", LONG_WHY, "prompt"),
    ]);
    let harness = open(a_story_with_whys(&whys), cx);
    assert!(!is_shown(&harness, "why-mark", cx));
    assert!(!is_shown(&harness, "why-mark-0", cx));

    let pane = bounds(&harness, "side-pane", cx);
    let from_the_writer = bounds(&harness, "why-text-0", cx);
    let from_the_prompt = bounds(&harness, "why-text-1", cx);
    let mark = bounds(&harness, "why-mark-1", cx);
    assert_eq!(from_the_writer.right(), pane.right() - px(16.));
    assert_eq!(mark.right(), from_the_writer.right());
    assert_eq!(from_the_prompt.right(), mark.left() - px(16.));
    assert_eq!(mark.top(), from_the_prompt.top());
    assert_eq!(mark.size.height, px(20.));
    assert!(from_the_prompt.size.height > from_the_writer.size.height);
}

#[gpui::test]
fn whys_that_all_come_from_your_prompt_have_one_mark_at_the_heading(cx: &mut TestAppContext) {
    let whys = json!([{"text": LONG_WHY, "repo": null, "from": "prompt"}]);
    let harness = open(a_story_with_whys(&whys), cx);
    let pane = bounds(&harness, "side-pane", cx);
    let text = bounds(&harness, "why-text-0", cx);
    assert!(!is_shown(&harness, "why-mark-0", cx));
    assert!(bounds(&harness, "why-mark", cx).bottom() <= text.top());
    assert_eq!(text.right(), pane.right() - px(16.));
}

#[gpui::test]
fn whys_from_the_writer_have_no_mark(cx: &mut TestAppContext) {
    let whys = json!([why("api", WHY, "writer"), why("web", LONG_WHY, "writer")]);
    let harness = open(a_story_with_whys(&whys), cx);
    for mark in ["why-mark", "why-mark-0", "why-mark-1"] {
        assert!(!is_shown(&harness, mark, cx), "{mark}");
    }
}

#[gpui::test]
fn the_files_go_a_to_z_while_an_arm_works(cx: &mut TestAppContext) {
    let harness = open(a_change_with_side_effects(), cx);
    arm_turn(&harness, method::ARM_TURN_STARTED, cx);
    let a_to_z = [
        "row:/w/api/a.test.ts",
        "row:/w/api/b.ts",
        C_ROW,
        "row:/w/web/a.ts",
    ];
    assert_eq!(rows(&harness, cx), a_to_z);
    story_changed(&harness, 9, cx);
    assert_eq!(harness.calls_to(method::STORY_GET), 1);

    arm_turn(&harness, method::ARM_TURN_ENDED, cx);
    assert_eq!(rows(&harness, cx)[0], "why");
    assert_eq!(harness.calls_to(method::STORY_GET), 2);
}

#[gpui::test]
fn an_arm_open_in_its_cli_keeps_the_files_a_to_z(cx: &mut TestAppContext) {
    let takod = a_change_with_side_effects();
    let mut attached = listed_arm("writer", "claude-code", false);
    attached["state"] = json!("attached");
    takod.set_reply(method::SESSION_GET, api_session(vec![attached]));
    let harness = open(takod, cx);
    assert_eq!(rows(&harness, cx)[0], "row:/w/api/a.test.ts");
    assert_eq!(harness.calls_to(method::STORY_GET), 0);
}

#[gpui::test]
fn a_story_that_doesnt_load_leaves_the_files_a_to_z(cx: &mut TestAppContext) {
    let takod = a_change_with_side_effects();
    takod.time_out_on(method::STORY_GET);
    let harness = open(takod, cx);
    assert_eq!(rows(&harness, cx)[0], "row:/w/api/a.test.ts");
    assert_eq!(harness.calls_to(method::STORY_GET), 1);

    let story = told(&[entry(API, None, &["b.ts"])], &[], 6);
    harness.takod.set_reply(method::STORY_GET, story);
    story_changed(&harness, 6, cx);
    assert_eq!(harness.calls_to(method::STORY_GET), 2);
    assert_eq!(rows(&harness, cx)[0], "why");
}

#[gpui::test]
fn the_app_reads_only_a_newer_story(cx: &mut TestAppContext) {
    let harness = open(a_change_with_side_effects(), cx);
    story_changed(&harness, 5, cx);
    assert_eq!(harness.calls_to(method::STORY_GET), 1);
    let story = told(&[entry(API, None, &["c.ts"])], &[], 7);
    harness.takod.set_reply(method::STORY_GET, story);
    story_changed(&harness, 7, cx);
    assert_eq!(harness.calls_to(method::STORY_GET), 2);
    assert_eq!(
        rows(&harness, cx),
        [
            "why",
            "heading:MainChange",
            C_ROW,
            "heading:SideEffects",
            "row:/w/api/a.test.ts",
            "row:/w/api/b.ts",
            "row:/w/web/a.ts",
        ]
    );
}

#[gpui::test]
fn a_click_opens_and_closes_a_side_effect(cx: &mut TestAppContext) {
    let harness = open(a_change_with_side_effects(), cx);
    let before = bounds(&harness, TEST_ROW, cx);
    harness.click(TEST_ROW, cx);
    assert!(read_files(&harness).contains(&"/w/api/a.test.ts".to_string()));
    let header = bounds(&harness, "file-/w/api/a.test.ts", cx);
    assert_eq!(bounds(&harness, TEST_ROW, cx), before);
    assert_eq!(header.top(), before.bottom());
    assert_eq!(added_lines(&harness, 0, cx), 9);

    harness.click(TEST_ROW, cx);
    assert!(!harness.is_on_screen("file-/w/api/a.test.ts", cx));
    assert_eq!(added_lines(&harness, 0, cx), 0);

    harness.click(C_ROW, cx);
    assert_eq!(added_lines(&harness, 2, cx), 3);
    assert_eq!(read_files(&harness).len(), 4);
}

#[gpui::test]
fn a_file_in_a_closed_side_effect_loads_only_when_you_open_it(cx: &mut TestAppContext) {
    let harness = open(a_change_with_side_effects(), cx);
    let before = read_files(&harness).len();
    let newer = |path, lines| Change {
        revision: 2,
        ..change(path, lines)
    };
    let changed = [newer("a.test.ts", 9), newer("b.ts", 2), newer("c.ts", 3)];
    let changed = worktree(API, "reader", &changed);
    let takod = &harness.takod;
    with_diffs(takod, API, &[("a.test.ts", 9)]);
    takod.notify_app(method::WORKTREE_CHANGED, Some(changed));
    cx.run_until_parked();
    assert_eq!(read_files(&harness)[before..], ["/w/api/b.ts"]);
    harness.click(TEST_ROW, cx);
    assert_eq!(read_files(&harness).last().unwrap(), "/w/api/a.test.ts");
}

#[gpui::test]
fn every_row_has_one_line_below_it_and_none_above(cx: &mut TestAppContext) {
    let harness = open(a_change_with_side_effects(), cx);
    let effect = bounds(&harness, TEST_ROW, cx);
    let file = bounds(&harness, C_ROW, cx);
    let header = bounds(&harness, "file-/w/web/a.ts", cx);
    assert_eq!(file.top(), effect.bottom());
    for row in [effect, file, header] {
        assert_eq!(row.size.height, px(36.));
        assert_eq!(row.size.width, bounds(&harness, "side-pane", cx).size.width);
    }
}

#[gpui::test]
fn a_header_stays_in_view_next_to_long_lines(cx: &mut TestAppContext) {
    let takod = takod_at_rest(&[worktree(API, "reader", &[change("a.ts", 1)])]);
    let long = format!("@@ -1 +1 @@\n-a\n+{}\n", "long ".repeat(400));
    let wide = FileDiff {
        patch: long,
        revision: 1,
        ..FileDiff::default()
    };
    takod.set_diff(Path::new(API), "a.ts", wide);
    let harness = open(takod, cx);
    let pane = bounds(&harness, "side-pane", cx);
    let header = |cx: &mut TestAppContext| bounds(&harness, "file-/w/api/a.ts", cx);
    assert_eq!(header(cx).size.width, pane.size.width);
    VisualTestContext::from_window(harness.window(cx).into(), cx).simulate_event(ScrollEvent {
        position: pane.center(),
        delta: ScrollDelta::Pixels(point(px(-300.), px(0.))),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
    assert_eq!(header(cx).left(), pane.left());
}

#[gpui::test]
fn a_click_in_files_opens_the_side_effect_of_the_file(cx: &mut TestAppContext) {
    let harness = open(a_change_with_side_effects(), cx);
    harness.click("files-tab", cx);
    harness.click("file-row-/w/api/a.test.ts", cx);
    assert!(harness.is_on_screen("file-/w/api/a.test.ts", cx));
    assert_eq!(added_lines(&harness, 0, cx), 9);
}

#[gpui::test]
fn the_why_is_in_view_when_the_story_comes(cx: &mut TestAppContext) {
    let harness = open(a_change_with_side_effects(), cx);
    arm_turn(&harness, method::ARM_TURN_STARTED, cx);
    arm_turn(&harness, method::ARM_TURN_ENDED, cx);
    let tabs = bounds(&harness, "diff-tab", cx);
    let why = bounds(&harness, "story-why", cx);
    assert!(why.top() - tabs.bottom() < px(12.), "{why:?}");
    assert_eq!(why.size.height, px(74.));
}

#[gpui::test]
fn you_keep_your_place_when_a_side_effect_far_down_opens(cx: &mut TestAppContext) {
    let takod = takod_at_rest(&[worktree(
        API,
        "reader",
        &[change("a.ts", 300), change("b.test.ts", 300)],
    )]);
    with_diffs(&takod, API, &[("a.ts", 300), ("b.test.ts", 300)]);
    let effect = entry(API, Some("One new test"), &["b.test.ts"]);
    let story = told(&[entry(API, None, &["a.ts"])], &[effect], 2);
    takod.set_reply(method::STORY_GET, story);
    let harness = open(takod, cx);
    scroll(&harness, -20_000., cx);
    let row = "side-effect:/w/api/b.test.ts";
    let before = bounds(&harness, row, cx);
    harness.click(row, cx);
    let after = bounds(&harness, row, cx);
    assert!((after.top() - before.top()).abs() < px(20.), "{after:?}");
}

#[gpui::test]
fn the_story_loads_again_after_the_app_reconnects(cx: &mut TestAppContext) {
    let harness = open(a_change_with_side_effects(), cx);
    harness.takod.close();
    cx.run_until_parked();
    assert_eq!(rows(&harness, cx)[0], "why");
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::STORY_GET), 2);
    assert_eq!(rows(&harness, cx)[0], "why");
}

#[gpui::test]
fn no_changes_need_no_story(cx: &mut TestAppContext) {
    let harness = open(takod_at_rest(&[worktree(API, "reader", &[])]), cx);
    assert_eq!(harness.calls_to(method::STORY_GET), 0);
    assert!(harness.is_on_screen("no-changes", cx));
}

#[gpui::test]
fn a_click_in_files_puts_the_header_at_the_top(cx: &mut TestAppContext) {
    let takod = takod_at_rest(&[worktree(
        API,
        "reader",
        &[change("a.ts", 300), change("b.test.ts", 300)],
    )]);
    with_diffs(&takod, API, &[("a.ts", 300), ("b.test.ts", 300)]);
    let effect = entry(API, Some("One new test"), &["b.test.ts"]);
    let story = told(&[entry(API, None, &["a.ts"])], &[effect], 2);
    takod.set_reply(method::STORY_GET, story);
    let harness = open(takod, cx);
    let top = bounds(&harness, "story-why", cx).top();
    harness.click("files-tab", cx);
    harness.click("file-row-/w/api/b.test.ts", cx);
    assert_eq!(bounds(&harness, "file-/w/api/b.test.ts", cx).top(), top);
}

const TESTS: &str = "Two new tests";

fn one_side_effect_with(paths: &'static [&'static str]) -> (Value, Value) {
    let mut files = vec![change("main.ts", 300)];
    files.extend(paths.iter().map(|path| change(path, 2)));
    let effect = entry(API, Some(TESTS), paths);
    let story = |revision| told(&[entry(API, None, &["main.ts"])], &[effect], revision);
    (worktree(API, "reader", &files), story(1))
}

fn open_with_side_effect(paths: &'static [&'static str], cx: &mut TestAppContext) -> Harness {
    let (changed, story) = one_side_effect_with(paths);
    let takod = takod_at_rest(&[changed]);
    with_diffs(&takod, API, &[("main.ts", 300), ("m.test.ts", 300)]);
    takod.set_reply(method::STORY_GET, story);
    open(takod, cx)
}

fn side_effect_changes_to(
    harness: &Harness,
    paths: &'static [&'static str],
    revision: u64,
    cx: &mut TestAppContext,
) {
    let (mut changed, mut story) = one_side_effect_with(paths);
    changed["revision"] = json!(revision);
    story["revision"] = json!(revision);
    harness.takod.set_reply(method::STORY_GET, story);
    harness
        .takod
        .notify_app(method::WORKTREE_CHANGED, Some(changed));
    story_changed(harness, revision, cx);
}

fn rows_after_the_heading(harness: &Harness, cx: &mut TestAppContext) -> Vec<String> {
    rows(harness, cx).split_off(4)
}

#[gpui::test]
fn an_open_side_effect_stays_open_when_it_gets_a_new_first_file(cx: &mut TestAppContext) {
    let harness = open_with_side_effect(&["m.test.ts"], cx);
    harness.click("files-tab", cx);
    harness.click("file-row-/w/api/m.test.ts", cx);
    side_effect_changes_to(&harness, &["a.test.ts", "m.test.ts"], 2, cx);
    let open_with_both = [
        "side-effect:/w/api/a.test.ts",
        "row:/w/api/a.test.ts",
        "row:/w/api/m.test.ts",
    ];
    assert_eq!(rows_after_the_heading(&harness, cx), open_with_both);

    side_effect_changes_to(&harness, &["a.test.ts"], 3, cx);
    assert_eq!(
        rows_after_the_heading(&harness, cx),
        ["side-effect:/w/api/a.test.ts", "row:/w/api/a.test.ts"]
    );
}

#[gpui::test]
fn an_open_side_effect_stays_open_when_its_first_file_goes_away(cx: &mut TestAppContext) {
    let harness = open_with_side_effect(&["a.test.ts", "m.test.ts"], cx);
    scroll(&harness, -20_000., cx);
    harness.click("side-effect:/w/api/a.test.ts", cx);
    side_effect_changes_to(&harness, &["m.test.ts"], 2, cx);
    let row = "side-effect:/w/api/m.test.ts";
    assert_eq!(
        rows_after_the_heading(&harness, cx),
        [row, "row:/w/api/m.test.ts"]
    );

    harness.click(row, cx);
    assert_eq!(rows_after_the_heading(&harness, cx), [row]);
    side_effect_changes_to(&harness, &["a.test.ts", "m.test.ts"], 3, cx);
    assert_eq!(
        rows_after_the_heading(&harness, cx),
        ["side-effect:/w/api/a.test.ts"]
    );
}

#[gpui::test]
fn you_keep_your_place_on_a_side_effect_that_gets_a_new_first_file(cx: &mut TestAppContext) {
    let harness = open_with_side_effect(&["m.test.ts"], cx);
    harness.click("files-tab", cx);
    harness.click("file-row-/w/api/m.test.ts", cx);
    scroll(&harness, 36., cx);
    let place = bounds(&harness, "side-effect:/w/api/m.test.ts", cx);
    side_effect_changes_to(&harness, &["a.test.ts", "m.test.ts"], 2, cx);
    let after = bounds(&harness, "side-effect:/w/api/a.test.ts", cx);
    assert!((after.top() - place.top()).abs() < px(20.), "{after:?}");
}

fn left_of_the_text(harness: &Harness, place: usize, cx: &mut TestAppContext) -> Pixels {
    let names = ["why-text-0", "why-text-1", "why-text-2"];
    bounds(harness, names[place], cx).left()
}

#[gpui::test]
fn repos_that_share_your_prompt_show_it_once_with_a_badge_for_each(cx: &mut TestAppContext) {
    let whys = json!([
        why("sync", WHY, "writer"),
        why("api", LONG_WHY, "prompt"),
        why("web", LONG_WHY, "prompt"),
    ]);
    let harness = open(a_story_with_whys(&whys), cx);
    assert!(!is_shown(&harness, "why-text-2", cx));
    let badges = ["why-badge-1-0", "why-badge-1-1"].map(|badge| bounds(&harness, badge, cx));
    assert_eq!(badges[1].left(), badges[0].right() + px(4.));

    let text = bounds(&harness, "why-text-1", cx);
    assert_eq!(text.left(), badges[1].right() + px(8.));
    assert_eq!(left_of_the_text(&harness, 0, cx), text.left());
    let mark = bounds(&harness, "why-mark-1", cx);
    assert_eq!(mark.top(), text.top());
    assert_eq!(text.right(), mark.left() - px(16.));
}

#[gpui::test]
fn four_badges_get_their_own_line_above_the_prompt(cx: &mut TestAppContext) {
    let whys = json!([
        why("sync", WHY, "writer"),
        why("api", LONG_WHY, "prompt"),
        why("web", LONG_WHY, "prompt"),
        why("infra", LONG_WHY, "prompt"),
        why("docs", LONG_WHY, "prompt"),
    ]);
    let harness = open(a_story_with_whys(&whys), cx);
    let pane = bounds(&harness, "side-pane", cx);
    let writers_badge = bounds(&harness, "why-badge-0-0", cx);
    let last_badge = bounds(&harness, "why-badge-1-3", cx);
    let text = bounds(&harness, "why-text-1", cx);
    let mark = bounds(&harness, "why-mark-1", cx);
    assert_eq!(text.left(), writers_badge.right() + px(8.));
    assert_eq!(left_of_the_text(&harness, 0, cx), text.left());
    assert_eq!(text.top(), mark.top() + px(22.));
    assert!(last_badge.bottom() < text.top());
    assert_eq!(text.right(), pane.right() - px(16.));
    assert_eq!(mark.right(), text.right());
}

#[gpui::test]
fn many_badges_wrap_and_all_show(cx: &mut TestAppContext) {
    let repos: Vec<String> = (0..40).map(|number| format!("repo-{number}")).collect();
    let mut whys = vec![why("sync", WHY, "writer")];
    whys.extend(repos.iter().map(|repo| why(repo, WHY, "prompt")));
    let harness = open(a_story_with_whys(&json!(whys)), cx);
    let first = bounds(&harness, "why-badge-1-0", cx);
    let last = bounds(&harness, "why-badge-1-39", cx);
    let mark = bounds(&harness, "why-mark-1", cx);
    let text = bounds(&harness, "why-text-1", cx);
    assert!(last.top() > first.bottom());
    assert!(last.right() < mark.left());
    assert!(text.top() >= last.bottom());
}
