use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    PlatformInput, Point, point,
};
use tako_protocol::RpcError;
use tako_protocol::git_host::NotReadyReason;
use tako_protocol::pull_request::PullRequests;
use tako_protocol::worktree::GitFailedData;

use self::states::*;
use super::right_pane::*;
use super::*;
use crate::connection::Connection;
use crate::side_pane::Tab;

pub mod states;

const LARGE_FILES_LINE: f32 = 610.;
const WEB_CHIP: Point<Pixels> = point(px(1164.), px(695.));
const OVER_SYNC_SERVICE: Point<Pixels> = point(px(1060.), px(707.));
const API: &str = "api";
const SYNC: &str = "sync-service";
const TOOLTIP_DELAY: Duration = Duration::from_secs(1);

struct Shot {
    name: &'static str,
    mockup: &'static str,
    state: fn() -> PullRequests,
    then: fn(&Stage, &mut HeadlessAppContext),
}

struct Stage {
    takod: Arc<FakeTakod>,
    window: WindowHandle<Workspace>,
}

impl Stage {
    fn change(
        &self,
        cx: &mut HeadlessAppContext,
        change: impl FnOnce(&mut Connection, &mut gpui::Context<Connection>),
    ) {
        cx.update(|cx| shell::connection(cx).update(cx, change));
        cx.run_until_parked();
    }

    fn show(&self, cx: &mut HeadlessAppContext) {
        cx.capture_screenshot(self.window.into())
            .expect("can't render the window");
        cx.run_until_parked();
    }

    fn send(&self, input: PlatformInput, cx: &mut HeadlessAppContext) {
        cx.update(|cx| {
            cx.update_window(self.window.into(), |_, window, cx| {
                window.dispatch_event(input, cx);
            })
        })
        .expect("can't send the input");
        self.show(cx);
    }

    fn review(&self, cx: &mut HeadlessAppContext) {
        self.change(cx, |connection, cx| {
            connection.review_the_push(session(), cx)
        });
    }

    fn hear(&self, state: &PullRequests, cx: &mut HeadlessAppContext) {
        self.takod.set_pull_requests(state.clone());
        let state = serde_json::to_value(state).expect("the state is JSON");
        self.takod
            .notify_app(method::PULL_REQUEST_CHANGED, Some(state));
        cx.run_until_parked();
    }

    fn refuse(&self, error: RpcError, cx: &mut HeadlessAppContext) {
        self.review(cx);
        self.takod.fail_with(method::PULL_REQUEST_OPEN, error);
        self.change(cx, |connection, cx| {
            let flow = connection.push_flow(&session());
            let shown = flow.and_then(|flow| flow.draft()).expect("a draft shows");
            connection.push_and_open(session(), shown, cx);
        });
    }
}

fn render(mode: ThemeMode, shot: &Shot) -> Picture {
    let mut cx = headless_app();
    let takod = three_repos();
    takod.set_settings_file(appearance_setting(mode));
    takod.set_pull_requests((shot.state)());
    let connector: Arc<dyn Connector> = Arc::new(FakeConnector::new(takod.clone(), true));
    cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
    cx.run_until_parked();
    let window = cx
        .open_window(size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT)), |window, cx| {
            let connection = shell::connection(cx);
            cx.new(|cx| Workspace::new(connection, window, cx))
        })
        .expect("can't open the headless window");
    cx.run_until_parked();
    cx.update(|cx| {
        window.update(cx, |workspace, _, cx| {
            workspace.select(Selection::Session(session()), cx);
            let pane = workspace.session_view().read(cx).side_pane().clone();
            pane.update(cx, |pane, cx| pane.pick(Tab::Story, cx));
        })
    })
    .expect("can't select in the window");
    cx.run_until_parked();
    let picture = |cx: &mut HeadlessAppContext| {
        cx.capture_screenshot(window.into())
            .expect("can't render the window")
    };
    picture(&mut cx);
    (shot.then)(&Stage { takod, window }, &mut cx);
    picture(&mut cx);
    cx.run_until_parked();
    let image = picture(&mut cx);
    Picture {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    }
}

fn preview(shots: &[Shot]) {
    let folder = output_folder();
    for shot in shots {
        let light = render(ThemeMode::Light, shot);
        let dark = render(ThemeMode::Dark, shot);
        let name = shot.name;
        write_png(&light, &folder.join(format!("{name}-light.png")));
        write_png(&dark, &folder.join(format!("{name}-dark.png")));
        let mockup = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(MOCKUPS)
            .join(format!("ship-a-feature/{}.png", shot.mockup));
        write_png(
            &side_by_side(&read_png(&mockup), &half_size(&light)),
            &folder.join(format!("{name}-side-by-side.png")),
        );
    }
}

fn go_on(stage: &Stage, updates: [Value; 2], cx: &mut HeadlessAppContext) {
    for update in updates {
        let update = json!({"arm": "writer", "update": update});
        stage.takod.notify_app(method::ARM_UPDATE, Some(update));
    }
    let started = json!({"arm": "writer"});
    stage
        .takod
        .notify_app(method::ARM_TURN_STARTED, Some(started));
    cx.run_until_parked();
}

fn go_on_from_the_newest(stage: &Stage, cx: &mut HeadlessAppContext) {
    go_on(stage, go_on_after_a_merge(true, true), cx);
}

fn go_on_from_the_one_on_your_mac(stage: &Stage, cx: &mut HeadlessAppContext) {
    go_on(stage, go_on_after_a_merge(false, true), cx);
}

fn go_on_with_no_pr(stage: &Stage, cx: &mut HeadlessAppContext) {
    go_on(stage, go_on_after_a_merge(true, false), cx);
}

fn done_in_the_sidebar(stage: &Stage, cx: &mut HeadlessAppContext) {
    let changed = json!({
        "session": session(),
        "state": "done",
        "waits_for": null,
        "pull_requests_ended": {"how": "merged", "at": jiff::Timestamp::now().to_string()},
    });
    stage.takod.notify_app(method::SESSION_STATE, Some(changed));
    cx.run_until_parked();
}

fn review(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.review(cx);
}

fn open_1_more_pr(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.change(cx, |connection, cx| connection.open_more_prs(session(), cx));
}

fn check_web(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.review(cx);
    let worktree = sample_worktree_folder(WEB);
    stage.change(cx, |connection, cx| {
        connection.include_in_the_push(session(), worktree, true, cx);
    });
}

fn nothing_more(_: &Stage, _: &mut HeadlessAppContext) {}

fn turn_protection_off(stage: &Stage, cx: &mut HeadlessAppContext) {
    let refused = RpcError::system_protection_is_off_for_pushes();
    stage.takod.fail_with(method::PULL_REQUEST_EDIT, refused);
    let worktree = sample_worktree_folder(WEB);
    stage.review(cx);
    stage.change(cx, |connection, cx| {
        connection.include_in_the_push(session(), worktree, true, cx);
    });
}

fn point_at_the_large_files(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.review(cx);
    stage.show(cx);
    let on_the_line = PlatformInput::MouseMove(MouseMoveEvent {
        position: point(px(460.), px(LARGE_FILES_LINE)),
        pressed_button: None,
        modifiers: Modifiers::none(),
    });
    stage.send(on_the_line, cx);
    cx.advance_clock(TOOLTIP_DELAY);
    cx.run_until_parked();
}

fn an_arm_works(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.review(cx);
    let started = json!({"arm": "writer"});
    stage
        .takod
        .notify_app(method::ARM_TURN_STARTED, Some(started));
    cx.run_until_parked();
}

fn the_changes_are_newer(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.review(cx);
    stage.hear(&newer_changes(), cx);
}

fn api_is_merged_after_you_looked(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.review(cx);
    stage.hear(&newer(one_merged_and_one_open()), cx);
}

fn api_is_closed_after_you_looked(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.review(cx);
    stage.hear(&newer(one_closed_and_one_open()), cx);
}

fn api_is_reopened_after_you_looked(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.review(cx);
    stage.hear(&newer(changes_to_push()), cx);
}

fn no_gh(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.refuse(not_ready(NotReadyReason::CliMissing), cx);
}

fn signed_out(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.refuse(not_ready(NotReadyReason::SignedOut), cx);
}

fn possible_secret(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.refuse(one_possible_secret(), cx);
}

fn several_possible_secrets(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.refuse(three_possible_secrets(), cx);
}

fn gh_doesnt_work(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.takod.fail_with(method::GIT_HOST_CHECK, gh_fails());
    stage.review(cx);
}

fn git_cant_read_sync_service(stage: &Stage, cx: &mut HeadlessAppContext) {
    let error = RpcError::git_failed(GitFailedData {
        command: Some("git status".to_string()),
        exit: Some(128),
        output: "fatal: index file corrupt".to_string(),
        repo: Some(sample().draft.repos[SYNC_SERVICE].repo.clone()),
    });
    stage.takod.fail_with(method::GIT_HOST_CHECK, error);
    stage.review(cx);
}

fn review_with_a_token_in_a_file(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.takod.keep_tokens_in_plain_text();
    stage.review(cx);
}

fn in_your_order() -> Vec<PathBuf> {
    [API, WEB, SYNC].map(sample_worktree_folder).to_vec()
}

fn move_web(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.change(cx, |connection, cx| {
        connection.merge_in_this_order(session(), in_your_order(), cx);
    });
}

fn pick_web_with_tab(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.show(cx);
    cx.update(|cx| {
        stage.window.update(cx, |workspace, window, cx| {
            let pane = workspace.session_view().read(cx).side_pane().read(cx);
            let card = pane.story().read(cx).merge_order_card().clone();
            let web = sample_worktree_folder(WEB);
            card.update(cx, |card, cx| card.focus_chip(&web, window, cx));
        })
    })
    .expect("can't pick the chip");
    stage.show(cx);
    stage.send(
        PlatformInput::KeyDown(KeyDownEvent {
            keystroke: Keystroke::parse("alt-left").expect("a key"),
            is_held: false,
            prefer_character_input: false,
        }),
        cx,
    );
}

fn drag_web(stage: &Stage, cx: &mut HeadlessAppContext) {
    stage.show(cx);
    let start = WEB_CHIP;
    let press = PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position: start,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    let to = |position| {
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::none(),
        })
    };
    let near = start + point(px(-10.), px(0.));
    for event in [press, to(near), to(OVER_SYNC_SERVICE)] {
        stage.send(event, cx);
    }
}

type Then = fn(&Stage, &mut HeadlessAppContext);

fn shot(name: &'static str, mockup: &'static str, state: fn() -> PullRequests, then: Then) -> Shot {
    Shot {
        name,
        mockup,
        state,
        then,
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn pull_request_summary_and_order() {
    preview(&[
        shot("11-summary", "11-diff-story", sample, nothing_more),
        shot(
            "107-pull-requests-open",
            "107-worktree-submodule-commits",
            all_open,
            nothing_more,
        ),
    ]);
}

fn open_the_tab(stage: &Stage, cx: &mut HeadlessAppContext) {
    cx.update(|cx| {
        stage.window.update(cx, |workspace, _, cx| {
            let pane = workspace.session_view().read(cx).side_pane().clone();
            pane.update(cx, |pane, cx| pane.pick(Tab::PullRequests, cx));
        })
    })
    .expect("can't pick the tab");
    cx.run_until_parked();
}

fn point_at_a_row(stage: &Stage, cx: &mut HeadlessAppContext) {
    open_the_tab(stage, cx);
    cx.capture_screenshot(stage.window.into())
        .expect("can't render the window");
    let on_the_row = PlatformInput::MouseMove(MouseMoveEvent {
        position: point(px(1_100.), px(120.)),
        pressed_button: None,
        modifiers: Modifiers::none(),
    });
    cx.update(|cx| {
        stage.window.update(cx, |_, window, cx| {
            window.dispatch_event(on_the_row, cx);
        })
    })
    .expect("can't move the pointer");
    cx.run_until_parked();
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn pull_requests_tab_screens() {
    const STATES: &str = "205-pull-requests-tab";
    preview(&[
        shot("205-checks-pass", STATES, checks_pass_and_run, open_the_tab),
        shot("205-checks-fail", STATES, checks_fail, open_the_tab),
        shot("205-ended", STATES, two_merged_and_one_closed, open_the_tab),
        shot("205-point", STATES, checks_pass_and_run, point_at_a_row),
    ]);
}

fn every_step_done(stage: &Stage, cx: &mut HeadlessAppContext) {
    every_step_is_done(&stage.takod);
    cx.run_until_parked();
}

fn the_tests_pass(stage: &Stage, cx: &mut HeadlessAppContext) {
    every_step_is_done(&stage.takod);
    the_tester_says("All 14 tests pass.", &stage.takod);
    cx.run_until_parked();
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn steps_done_screens() {
    const STATES: &str = "237-activity";
    preview(&[
        shot("237-tests-pass", STATES, sample, the_tests_pass),
        shot("237-no-tests", STATES, sample, every_step_done),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn summary_check_screens() {
    const STATES: &str = "207-summary-check";
    preview(&[
        shot(
            "11-findings",
            "11-diff-story",
            check_found_something,
            nothing_more,
        ),
        shot("207-not-checked", STATES, not_checked_yet, nothing_more),
        shot("207-runs", STATES, check_runs, nothing_more),
        shot("207-fixed", STATES, fixed_after_the_check, nothing_more),
        shot("207-nothing-to-fix", STATES, nothing_to_fix, nothing_more),
        shot(
            "207-files-changed",
            STATES,
            files_changed_after_the_check,
            nothing_more,
        ),
        shot("207-no-result", STATES, check_gave_no_result, nothing_more),
        shot("207-not-offered", STATES, agent_cant_check, nothing_more),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn review_card_screens() {
    const STATES: &str = "165-review-card-states";
    preview(&[
        shot("50-review-card", "50-review-card", sample, review),
        shot(
            "164-another-project",
            "164-review-card-another-project",
            to_another_project,
            review,
        ),
        shot("165-no-summary", STATES, no_summary, review),
        shot("165-no-repo-checked", STATES, no_repo_is_checked, review),
        shot("165-an-arm-works", STATES, sample, an_arm_works),
        shot("165-another-branch", STATES, on_another_branch, review),
        shot("165-newer-changes", STATES, sample, the_changes_are_newer),
        shot("165-another-host", STATES, to_another_host, review),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn hidden_characters_in_pull_requests_screens() {
    preview(&[
        shot(
            "11-hidden-characters",
            "11-diff-story",
            with_hidden_characters,
            nothing_more,
        ),
        shot(
            "50-hidden-characters",
            "50-review-card",
            with_hidden_characters,
            review,
        ),
        shot(
            "188-hidden-characters",
            "188-push-changes",
            hidden_characters_in_a_commit_message,
            review,
        ),
        shot(
            "166-hidden-characters",
            "166-push-stopped",
            commit_fails_on_hidden_characters,
            nothing_more,
        ),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn push_place_and_protection_screens() {
    const PLACE: &str = "177-push-place-and-protection";
    const LARGE_FILES: &str = "181-push-large-files";
    const PROTECTION: &str = "182-protection-off-with-summary";
    preview(&[
        shot("177-several-push-urls", PLACE, several_push_urls, review),
        shot(
            "177-push-url-changed",
            PLACE,
            push_url_changed,
            nothing_more,
        ),
        shot("177-review-again", PLACE, to_a_new_push_url, review),
        shot(
            "181-large-files",
            LARGE_FILES,
            large_files,
            point_at_the_large_files,
        ),
        shot(
            "181-server-unknown",
            LARGE_FILES,
            large_files_somewhere,
            point_at_the_large_files,
        ),
        shot(
            "181-server-changed",
            LARGE_FILES,
            large_files_server_changed,
            nothing_more,
        ),
        shot(
            "181-review-again",
            LARGE_FILES,
            large_files_at_a_new_server,
            review,
        ),
        shot(
            "182-no-summary",
            PROTECTION,
            no_summary,
            turn_protection_off,
        ),
        shot(
            "182-with-a-summary",
            PROTECTION,
            sample,
            turn_protection_off,
        ),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_host_screens() {
    const NO_HOST: &str = "189-no-host-to-use";
    const CANCEL: &str = "195-cancel-host-questions";
    preview(&[
        shot("195-unknown-host", CANCEL, on_an_unknown_host, review),
        shot("195-no-remote", CANCEL, with_no_remote, review),
        shot(
            "189-something-else",
            NO_HOST,
            on_another_kind_of_host,
            review,
        ),
        shot("189-left-out", NO_HOST, left_out_with_no_remote, review),
        shot("189-gh-fails", NO_HOST, sample, gh_doesnt_work),
        shot("189-push-fails", NO_HOST, push_fails, nothing_more),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn last_states_of_a_git_host() {
    const LAST: &str = "214-git-hosts-last-states";
    preview(&[
        shot("214-git-failed", LAST, sample, git_cant_read_sync_service),
        shot("214-no-git-host", LAST, on_no_git_host, review),
        shot(
            "214-lfs-was-unknown",
            LAST,
            from_an_unknown_large_files_server,
            nothing_more,
        ),
        shot(
            "214-lfs-is-unknown",
            LAST,
            to_an_unknown_large_files_server,
            nothing_more,
        ),
        shot("214-gitlab", LAST, web_is_on_gitlab, review),
        shot(
            "214-token",
            LAST,
            api_and_web,
            review_with_a_token_in_a_file,
        ),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn move_a_repo_in_the_merge_order() {
    const MOVE: &str = "215-move-merge-order";
    preview(&[
        shot("215-takos-order", MOVE, with_a_reason, nothing_more),
        shot("215-drag", MOVE, with_a_reason, drag_web),
        shot("215-your-order", MOVE, with_a_reason, move_web),
        shot("215-keyboard", MOVE, with_a_reason, pick_web_with_tab),
        shot("215-opened", MOVE, all_open, move_web),
        shot("215-opening", MOVE, opening_in_takos_order, nothing_more),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn push_changes_screens() {
    const CHANGES: &str = "188-push-changes";
    preview(&[
        shot(
            "188-changes-to-push",
            CHANGES,
            changes_to_push,
            nothing_more,
        ),
        shot("188-push-changes", CHANGES, changes_to_push, review),
        shot("188-no-message", CHANGES, changes_with_no_message, review),
        shot("188-pushing", CHANGES, pushing_changes, nothing_more),
        shot(
            "188-push-fails",
            CHANGES,
            changes_that_dont_push,
            nothing_more,
        ),
        shot("188-pr-ready", CHANGES, all_open, nothing_more),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn after_a_merge_screens() {
    const MERGED: &str = "192-after-a-merge";
    preview(&[
        shot("192-every-one-merged", MERGED, every_one_is_merged, review),
        shot(
            "192-one-merged-one-open",
            MERGED,
            one_merged_and_one_open,
            review,
        ),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn go_on_after_a_merge_screens() {
    const GO_ON: &str = "206-go-on-after-a-merge";
    preview(&[
        shot("206-newest", GO_ON, all_merged, go_on_from_the_newest),
        shot(
            "206-on-your-mac",
            GO_ON,
            all_merged,
            go_on_from_the_one_on_your_mac,
        ),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn merged_with_no_pr_screens() {
    const NO_PR: &str = "208-merged-with-no-pr";
    preview(&[
        shot(
            "208-one-repo",
            NO_PR,
            one_merged_with_no_pr,
            done_in_the_sidebar,
        ),
        shot(
            "208-three-repos",
            NO_PR,
            some_merged_with_no_pr,
            done_in_the_sidebar,
        ),
        shot("208-changes", NO_PR, no_pr_and_changes, done_in_the_sidebar),
        shot(
            "208-submodule-commits",
            NO_PR,
            no_pr_and_submodule_commits,
            done_in_the_sidebar,
        ),
        shot(
            "208-env-file",
            NO_PR,
            no_pr_and_an_env_file,
            done_in_the_sidebar,
        ),
        shot("208-go-on", NO_PR, one_merged_with_no_pr, go_on_with_no_pr),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn left_worktree_screens() {
    preview(&[
        shot(
            "86-worktree-kept",
            "86-worktree-kept",
            merged_with_an_env_file,
            nothing_more,
        ),
        shot(
            "87-worktree-question",
            "87-worktree-question",
            merged_with_changes,
            nothing_more,
        ),
        shot(
            "107-submodule-commits",
            "107-worktree-submodule-commits",
            merged_with_submodule_commits,
            nothing_more,
        ),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn closed_or_merged_screens() {
    const ENDED: &str = "197-pr-closed-or-merged";
    preview(&[
        shot("197-closed", ENDED, one_closed_and_one_open, review),
        shot(
            "197-merged-after-you-looked",
            ENDED,
            changes_to_push,
            api_is_merged_after_you_looked,
        ),
        shot(
            "197-closed-after-you-looked",
            ENDED,
            changes_to_push,
            api_is_closed_after_you_looked,
        ),
        shot(
            "197-merged-during-the-push",
            ENDED,
            merged_during_the_push,
            nothing_more,
        ),
        shot(
            "197-closed-during-the-push",
            ENDED,
            closed_during_the_push,
            nothing_more,
        ),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn reopened_or_ended_screens() {
    const REOPENED_OR_ENDED: &str = "199-pr-opened-again-or-ended";
    preview(&[
        shot(
            "199-reopened-after-you-looked",
            REOPENED_OR_ENDED,
            one_closed_and_one_open,
            api_is_reopened_after_you_looked,
        ),
        shot(
            "199-merged-in-the-sidebar",
            REOPENED_OR_ENDED,
            merged_during_the_push,
            nothing_more,
        ),
        shot(
            "199-closed-in-the-sidebar",
            REOPENED_OR_ENDED,
            closed_during_the_push,
            nothing_more,
        ),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn left_out_repo_screens() {
    const LEFT_OUT: &str = "194-left-out-repo";
    preview(&[
        shot(
            "194-nothing-else-is-new",
            LEFT_OUT,
            web_is_left_out,
            nothing_more,
        ),
        shot(
            "194-sync-service-changed-too",
            LEFT_OUT,
            changes_with_web_left_out,
            nothing_more,
        ),
        shot(
            "194-open-1-more-pr",
            LEFT_OUT,
            web_is_left_out,
            open_1_more_pr,
        ),
        shot(
            "194-web-left-out",
            LEFT_OUT,
            changes_with_web_left_out,
            review,
        ),
        shot(
            "194-you-checked-web",
            LEFT_OUT,
            changes_with_web_left_out,
            check_web,
        ),
    ]);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn push_stopped_screens() {
    const STOPPED: &str = "166-push-stopped";
    preview(&[
        shot("51-no-gh", "51-no-gh", sample, no_gh),
        shot("52-gh-signed-out", "52-gh-signed-out", sample, signed_out),
        shot(
            "54-possible-secret",
            "54-possible-secret",
            sample,
            possible_secret,
        ),
        shot(
            "61-push-rejected",
            "61-push-rejected",
            push_rejected,
            nothing_more,
        ),
        shot(
            "62-second-pr-fails",
            "62-second-pr-fails",
            second_pr_fails,
            nothing_more,
        ),
        shot("166-while-it-runs", STOPPED, pushing, nothing_more),
        shot(
            "166-changed",
            STOPPED,
            changed_before_the_commit,
            nothing_more,
        ),
        shot("166-commit-fails", STOPPED, commit_fails, nothing_more),
        shot(
            "166-secret-in-commit",
            STOPPED,
            secret_in_the_new_commit,
            nothing_more,
        ),
        shot(
            "166-several-secrets",
            STOPPED,
            sample,
            several_possible_secrets,
        ),
        shot("166-not-linked", STOPPED, cant_link, nothing_more),
        shot(
            "166-cant-read-the-url",
            STOPPED,
            cant_read_the_url,
            nothing_more,
        ),
    ]);
}
