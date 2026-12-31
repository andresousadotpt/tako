use serde_json::Value;

use super::*;

pub fn turn_on(harness: &Harness, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    VisualTestContext::from_window(window.into(), cx).simulate_accessibility_activation();
    cx.run_until_parked();
}

pub fn tree(harness: &Harness, cx: &mut TestAppContext) -> Value {
    let window = harness.window(cx);
    let mut window = VisualTestContext::from_window(window.into(), cx);
    let json = window.update(|window, _| window.debug_a11y_tree_json());
    serde_json::from_str(&json.expect("no tree for VoiceOver")).unwrap()
}

pub fn told<'a>(tree: &'a Value, element: &str, role: &str) -> Vec<&'a Value> {
    let element = format!("Name(\"{element}\")");
    everything_told(tree)
        .filter(|node| node["element_id"] == element.as_str())
        .map(|node| &node["aria"])
        .filter(|told| told["role"] == role)
        .collect()
}

fn everything_told(tree: &Value) -> impl Iterator<Item = &Value> {
    tree["nodes"].as_object().unwrap().values()
}

pub fn has_the_focus(tree: &Value) -> &Value {
    &tree["nodes"][tree["gpui_focus"].as_str().expect("nothing has the focus")]["aria"]
}

pub fn says(tree: &Value, role: &str, value: &str) -> bool {
    everything_told(tree).any(|node| node["aria"]["role"] == role && node["aria"]["value"] == value)
}

fn names_of(tree: &Value, role: &str) -> Vec<String> {
    everything_told(tree)
        .filter(|node| node["aria"]["role"] == role)
        .map(|node| node["aria"]["label"].as_str().unwrap_or("").to_string())
        .collect()
}

fn home_with_a_session(cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    let mut shown = session("api", "/code/api");
    shown.title.yours = Some("Fix the login".to_string());
    takod.set_sessions(vec![shown]);
    let harness = Harness::start_with(cx, takod, true);
    turn_on(&harness, cx);
    harness
}

#[gpui::test]
fn voiceover_reaches_every_page_and_session(cx: &mut TestAppContext) {
    let harness = home_with_a_session(cx);
    let names = names_of(&tree(&harness, cx), "Button");
    let pages = Page::IN_THE_NAV.map(|page| page.label().to_string());
    let others = [
        labels::NEW_SESSION,
        labels::COMMAND_PALETTE,
        "Settings",
        "You: Progress",
        "Fix the login",
    ];
    for wanted in pages.into_iter().chain(others.map(str::to_string)) {
        let found = names.iter().filter(|name| **name == wanted).count();
        assert_eq!(found, 1, "{wanted} in {names:?}");
    }
}

#[gpui::test]
fn every_button_has_a_name(cx: &mut TestAppContext) {
    let harness = home_with_a_session(cx);
    for page in Page::ALL {
        harness.click(page.id(), cx);
        let names = names_of(&tree(&harness, cx), "Button");
        assert!(names.iter().all(|name| !name.is_empty()), "{names:?}");
    }
}

#[test]
fn voiceover_follows_the_focus_in_a_window_of_gpui() {
    assert!(tako_platform::voiceover::follow_the_focus());
}
