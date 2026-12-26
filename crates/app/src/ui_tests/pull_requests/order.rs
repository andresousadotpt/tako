use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, point};
use tako_protocol::pull_request::{FailedStepReason, SendStep};

use super::summary::chips;
use super::*;

const TAKOS_ORDER: [&str; 3] = [API, SYNC, WEB];
const YOUR_ORDER: [&str; 3] = [API, WEB, SYNC];
const API: &str = "api";
const SYNC: &str = "sync-service";
const WEB: &str = "web";

fn places(names: [&str; 3]) -> Vec<PathBuf> {
    names.map(worktree).to_vec()
}

fn shown_order(harness: &Harness, cx: &mut TestAppContext) -> Vec<PathBuf> {
    let chips = chips(harness, cx).into_iter();
    chips.map(|chip| chip.worktree).collect()
}

fn order(names: [&str; 3]) -> Value {
    json!({"kind": "order", "worktrees": places(names)})
}

fn bounds_of(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) -> Bounds<Pixels> {
    let window = harness.window(cx).into();
    let mut window = VisualTestContext::from_window(window, cx);
    window.debug_bounds(selector).expect("it shows")
}

fn drag_to(harness: &Harness, chip: &'static str, to: Point<Pixels>, cx: &mut TestAppContext) {
    let from = bounds_of(harness, chip, cx).center();
    let window = harness.window(cx).into();
    let mut window = VisualTestContext::from_window(window, cx);
    window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    for at in [from + point(px(0.), px(8.)), to] {
        window.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
        window.run_until_parked();
    }
}

fn let_go(harness: &Harness, at: Point<Pixels>, cx: &mut TestAppContext) {
    let window = harness.window(cx).into();
    let mut window = VisualTestContext::from_window(window, cx);
    window.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

fn drop_on(harness: &Harness, chip: &'static str, target: &'static str, cx: &mut TestAppContext) {
    let to = bounds_of(harness, target, cx).center();
    drag_to(harness, chip, to, cx);
    let_go(harness, to, cx);
}

fn press(harness: &Harness, keys: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), keys);
    cx.run_until_parked();
}

fn focus_the_chip(harness: &Harness, name: &str, cx: &mut TestAppContext) {
    let wanted = worktree(name);
    let has_focus = |cx: &mut TestAppContext| {
        harness
            .window(cx)
            .update(cx, |workspace, window, cx| {
                let pane = workspace.session_view().read(cx).side_pane().read(cx);
                let story = pane.story().read(cx);
                story.merge_order_card().read(cx).focused_chip(window) == Some(wanted.clone())
            })
            .unwrap()
    };
    for _ in 0..80 {
        if has_focus(cx) {
            return;
        }
        press(harness, "tab", cx);
    }
    panic!("Tab never picks {name}");
}

#[gpui::test]
fn a_dragged_repo_shows_where_it_lands_and_moves_there(cx: &mut TestAppContext) {
    let harness = open(with_a_reason(), cx);
    assert_eq!(shown_order(&harness, cx), places(TAKOS_ORDER));
    assert!(harness.is_on_screen("merge-reason", cx));
    let web = bounds_of(&harness, "merge-web", cx);
    let sync = bounds_of(&harness, "merge-sync-service", cx);
    drag_to(&harness, "merge-web", sync.center(), cx);
    assert_eq!(bounds_of(&harness, "empty-merge-place", cx), web);
    let line = bounds_of(&harness, "merge-landing-line", cx);
    assert!(line.right() < sync.left() && line.top() < sync.top());
    let_go(&harness, sync.center(), cx);
    assert_eq!(shown_order(&harness, cx), places(YOUR_ORDER));
    assert_eq!(edits(&harness), [order(YOUR_ORDER)]);
    assert!(!harness.is_on_screen("merge-reason", cx));
    assert!(!harness.is_on_screen("empty-merge-place", cx));
    assert!(!harness.is_on_screen("merge-landing-line", cx));
}

#[gpui::test]
fn a_repo_dropped_outside_the_order_stays(cx: &mut TestAppContext) {
    let harness = open(with_a_reason(), cx);
    let sync = bounds_of(&harness, "merge-sync-service", cx).center();
    drag_to(&harness, "merge-web", sync, cx);
    let outside = point(px(20.), px(20.));
    drag_to_from_there(&harness, outside, cx);
    assert!(!harness.is_on_screen("merge-landing-line", cx));
    let_go(&harness, outside, cx);
    assert!(!harness.is_on_screen("empty-merge-place", cx));
    assert_eq!(shown_order(&harness, cx), places(TAKOS_ORDER));
    assert!(edits(&harness).is_empty());
}

fn drag_to_from_there(harness: &Harness, to: Point<Pixels>, cx: &mut TestAppContext) {
    let window = harness.window(cx).into();
    let mut window = VisualTestContext::from_window(window, cx);
    window.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

#[gpui::test]
fn the_keyboard_moves_the_repo_tab_picked(cx: &mut TestAppContext) {
    let harness = open(with_a_reason(), cx);
    focus_the_chip(&harness, WEB, cx);
    press(&harness, "alt-left", cx);
    assert_eq!(shown_order(&harness, cx), places(YOUR_ORDER));
    press(&harness, "alt-left", cx);
    press(&harness, "alt-left", cx);
    assert_eq!(shown_order(&harness, cx), places([WEB, API, SYNC]));
    press(&harness, "alt-right", cx);
    assert_eq!(shown_order(&harness, cx), places(YOUR_ORDER));
    let sent = [
        order(YOUR_ORDER),
        order([WEB, API, SYNC]),
        order(YOUR_ORDER),
    ];
    assert_eq!(edits(&harness), sent);
}

#[gpui::test]
fn a_repo_you_left_out_keeps_its_place(cx: &mut TestAppContext) {
    let mut state = sample();
    state.draft.repos[SYNC_SERVICE].included = false;
    let harness = open(state, cx);
    drop_on(&harness, "merge-web", "merge-api", cx);
    assert_eq!(edits(&harness), [order([WEB, SYNC, API])]);
}

#[gpui::test]
fn a_click_opens_the_pr_and_a_drag_only_moves_it(cx: &mut TestAppContext) {
    let harness = open(all_open(), cx);
    drop_on(&harness, "merge-web", "merge-sync-service", cx);
    assert_eq!(cx.opened_url(), None);
    assert_eq!(shown_order(&harness, cx), places(YOUR_ORDER));
    harness.click("merge-web", cx);
    let web = chips(&harness, cx)[1].opened.clone().unwrap();
    assert_eq!(cx.opened_url(), Some(web.url));
    assert_eq!(card(&harness, cx), None);
}

#[gpui::test]
fn the_repos_stay_while_tako_pushes(cx: &mut TestAppContext) {
    let mut state = second_pr_fails();
    state.sending = true;
    let harness = open(state, cx);
    let before = shown_order(&harness, cx);
    drop_on(&harness, "merge-web", "merge-sync-service", cx);
    assert_eq!(shown_order(&harness, cx), before);
    assert!(edits(&harness).is_empty());
}

#[gpui::test]
fn the_review_card_follows_your_order_and_still_pushes(cx: &mut TestAppContext) {
    let harness = review(with_a_reason(), cx);
    drop_on(&harness, "merge-web", "merge-api", cx);
    let rows = reviewed(&harness, cx).rows.into_iter();
    let rows: Vec<PathBuf> = rows.map(|row| row.worktree).collect();
    assert_eq!(rows, places([WEB, API, SYNC]));
    harness.click("push-and-open", cx);
    assert_eq!(opens(&harness).len(), 1);
}

#[gpui::test]
fn links_that_fail_after_a_move_show_even_after_cancel(cx: &mut TestAppContext) {
    let harness = open(all_open(), cx);
    harness
        .window(cx)
        .update(cx, |_, _, cx| {
            let connection = shell::connection(cx);
            connection.update(cx, |connection, cx| {
                connection.cancel_the_push(session(), cx);
            });
        })
        .unwrap();
    cx.run_until_parked();
    let mut state = newer(all_open());
    state.draft.repos[0].failed = Some(tako_testkit::sample_failed_step(
        SendStep::Link,
        FailedStepReason::Command,
        "HTTP 502",
    ));
    hear(&harness, &state, cx);
    let title = "The PRs are open, but the links are missing";
    assert_eq!(told(&harness, cx).title, title);
}
