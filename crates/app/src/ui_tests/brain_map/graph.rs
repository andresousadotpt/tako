use std::time::Duration;

use gpui::{MouseButton, ScrollDelta, ScrollEvent};

use super::*;

const A_STEP: Duration = Duration::from_millis(1_600);

#[gpui::test]
fn the_page_opens_on_the_graph_of_this_month(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    assert!(page.shows("graph", cx));
    assert!(page.shows("node-Retries", cx));
    assert!(page.shows("other-repos", cx));
    let asked = page.last_sent(method::LEARNER_GRAPH);
    assert_eq!(asked["worked_on"], "this_month");
    assert_eq!(asked["show"], "everything");
}

#[gpui::test]
fn a_concept_shows_its_card_until_esc(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    page.click("node-Caching", cx);
    assert!(page.shows("concept-card", cx));
    assert!(page.shows("picked-node", cx));
    assert!(!page.shows("bridge-box", cx));
    page.press("escape", cx);
    assert!(!page.shows("concept-card", cx));
}

#[gpui::test]
fn code_shows_the_card_of_its_area(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    page.click("node-src/net.ts", cx);
    assert!(page.shows("area-card", cx));
    let asked = page.last_sent(method::LEARNER_MAP);
    assert_eq!(asked["folder"], "src/");
    assert_eq!(asked["filter"], "net.ts");
}

#[gpui::test]
fn later_puts_the_bridge_away(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    page.click("bridge", cx);
    assert!(page.shows("bridge-box", cx));
    page.click("later", cx);
    assert!(!page.shows("bridge-box", cx));
    assert!(!page.shows("bridge", cx));
    assert!(page.shows("concept-card", cx));
}

#[gpui::test]
fn show_me_starts_a_session_about_the_bridge(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    page.click("bridge", cx);
    page.click("show-me", cx);
    let text = page.new_session_text(cx);
    assert!(text.starts_with("I know retries from api."), "{text}");
    assert!(text.contains("src/fetch.ts"), "{text}");
}

#[gpui::test]
fn a_closed_repo_opens_beside_the_open_one(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    page.click("node-web", cx);
    let asked = page.last_sent(method::LEARNER_GRAPH);
    assert_eq!(asked["open"], json!([API, WEB]));
}

#[gpui::test]
fn worked_on_and_show_ask_for_another_part(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    page.click("worked-on", cx);
    page.press("down", cx);
    page.press("enter", cx);
    let asked = page.last_sent(method::LEARNER_GRAPH);
    assert_eq!(asked["worked_on"], "this_week");
    page.click("show-in-the-graph", cx);
    page.press("down", cx);
    page.press("enter", cx);
    let asked = page.last_sent(method::LEARNER_GRAPH);
    assert_eq!(asked["show"], "changed_this_week");
}

#[gpui::test]
fn esc_clears_a_search_that_finds_nothing(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    let mut nothing = a_graph();
    nothing["nodes"] = json!([]);
    nothing["links"] = json!([]);
    page.harness.takod.set_reply(method::LEARNER_GRAPH, nothing);
    page.click("search-the-graph", cx);
    page.type_text("kafka", cx);
    assert!(page.asked_with(method::LEARNER_GRAPH, "search", "kafka"));
    assert!(page.shows("nothing-fits", cx));
    page.harness
        .takod
        .set_reply(method::LEARNER_GRAPH, a_graph());
    page.press("escape", cx);
    assert_eq!(page.last_sent(method::LEARNER_GRAPH)["search"], "");
    assert!(page.shows("graph", cx));
}

#[gpui::test]
fn a_drag_moves_the_graph_and_fit_brings_it_back(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    let start = page.left_of("node-Retries", cx);
    let mut window = VisualTestContext::from_window(page.harness.window(cx).into(), cx);
    let graph = window.debug_bounds("graph").unwrap();
    let from = graph.origin + point(px(12.), px(12.));
    let to = from + point(px(40.), px(0.));
    window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    assert_eq!(page.left_of("node-Retries", cx), start + 40.);
    page.click("show-all-of-it", cx);
    assert_eq!(page.left_of("node-Retries", cx), start);
}

#[gpui::test]
fn scrolling_moves_the_graph_and_zooming_brings_it_closer(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    let start = page.left_of("node-Retries", cx);
    let mut window = VisualTestContext::from_window(page.harness.window(cx).into(), cx);
    let graph = window.debug_bounds("graph").unwrap();
    window.simulate_event(ScrollEvent {
        position: graph.origin + point(px(12.), px(12.)),
        delta: ScrollDelta::Pixels(point(px(-30.), px(0.))),
        ..ScrollEvent::default()
    });
    assert_eq!(page.left_of("node-Retries", cx), start - 30.);
    let width = |cx: &mut TestAppContext| {
        let mut window = VisualTestContext::from_window(page.harness.window(cx).into(), cx);
        window.debug_bounds("node-Retries").unwrap().size.width
    };
    let before = width(cx);
    page.click("zoom-in", cx);
    assert!(width(cx) > before);
    page.click("zoom-out", cx);
    assert!((width(cx) - before).abs() < px(0.1));
}

#[gpui::test]
fn the_replay_plays_each_step_and_stops(cx: &mut TestAppContext) {
    let step = |name: &str| {
        let change = json!({"area": {"kind": "concept", "name": name}, "before": 1, "after": 4});
        json!({"at": "2026-12-28T10:00:00Z", "why": {"kind": "read"}, "moved": [change]})
    };
    let week = json!({"steps": [step("Retries"), step("Caching")]});
    let page = BrainMap::open_with(|takod| takod.set_reply(method::LEARNER_REPLAY, week), cx);
    page.click("replay-this-week", cx);
    assert!(page.shows("stop-the-replay", cx));
    page.press("escape", cx);
    assert!(!page.shows("replay", cx));
    page.click("replay-this-week", cx);
    for _ in 0..2 {
        assert!(page.shows("stop-the-replay", cx));
        cx.executor().advance_clock(A_STEP);
        cx.run_until_parked();
    }
    cx.executor().advance_clock(A_STEP);
    cx.run_until_parked();
    assert!(!page.shows("replay", cx));
}

#[gpui::test]
fn a_quiet_week_says_so(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    page.click("replay-this-week", cx);
    cx.executor().advance_clock(A_STEP * 3);
    cx.run_until_parked();
    assert!(page.shows("replay", cx));
    assert!(!page.shows("stop-the-replay", cx));
    page.press("escape", cx);
    assert!(!page.shows("replay", cx));
}

#[gpui::test]
fn the_first_day_leads_to_the_repo_map(cx: &mut TestAppContext) {
    let mut first_day = a_graph();
    first_day["concepts"] = json!(0);
    first_day["nodes"] = json!([{"kind": "code", "repo": API, "path": "src/", "level": 0}]);
    first_day["links"] = json!([]);
    let page = BrainMap::open_with(
        |takod| takod.set_reply(method::LEARNER_GRAPH, first_day),
        cx,
    );
    assert!(page.shows("no-concepts-yet", cx));
    page.click("open-the-repo-map", cx);
    assert!(page.shows("boxes", cx));
}

#[gpui::test]
fn a_graph_it_cant_draw_offers_try_again(cx: &mut TestAppContext) {
    let error = RpcError::new(code::INTERNAL_ERROR, "can't read concepts.json: line 4");
    let page = BrainMap::open_with(|takod| takod.fail_with(method::LEARNER_GRAPH, error), cx);
    assert!(page.shows("cant-draw", cx));
    page.harness.takod.answer_again(method::LEARNER_GRAPH);
    page.click("read-the-map-again", cx);
    assert!(page.shows("graph", cx));
}

#[gpui::test]
fn a_narrow_window_puts_the_card_over_the_graph(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    page.resize_to(NARROW, cx);
    assert!(!page.shows("graph-legend", cx));
    page.click("node-Retries", cx);
    assert!(page.shows("small-concept-card", cx));
    assert!(!page.shows("concept-card", cx));
    page.click("close-the-card", cx);
    assert!(!page.shows("small-concept-card", cx));
}
