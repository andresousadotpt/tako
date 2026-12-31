use super::*;

#[gpui::test]
fn the_newest_repo_shows_first(cx: &mut TestAppContext) {
    let page = BrainMap::open_the_repo_map(cx);
    assert!(page.shows("boxes", cx));
    let asked = page.last_sent(method::LEARNER_MAP);
    assert_eq!(asked["repo"], API);
    assert_eq!(asked["folder"], "");
}

#[gpui::test]
fn a_box_shows_its_card_and_a_second_click_opens_the_folder(cx: &mut TestAppContext) {
    let page = BrainMap::open_the_repo_map(cx);
    page.click("area-src/auth/", cx);
    assert!(page.shows("area-card", cx));
    assert!(page.shows("high-stakes", cx));
    assert!(!page.shows("open-in-the-editor", cx));
    page.click("area-src/auth/", cx);
    assert!(!page.shows("area-card", cx));
    assert_eq!(page.last_sent(method::LEARNER_MAP)["folder"], "src/auth/");
    page.click("crumb-0", cx);
    assert_eq!(page.last_sent(method::LEARNER_MAP)["folder"], "");
}

#[gpui::test]
fn esc_closes_the_card(cx: &mut TestAppContext) {
    let page = BrainMap::open_the_repo_map(cx);
    page.click("row-src/net.ts", cx);
    assert!(page.shows("open-in-the-editor", cx));
    page.press("escape", cx);
    assert!(!page.shows("area-card", cx));
}

#[gpui::test]
fn the_list_filters_and_sorts(cx: &mut TestAppContext) {
    let page = BrainMap::open_the_repo_map(cx);
    page.click("filter-the-list", cx);
    page.type_text("auth", cx);
    assert!(page.asked_with(method::LEARNER_MAP, "filter", "auth"));
    page.click("sort-the-list", cx);
    page.press("up", cx);
    page.press("enter", cx);
    assert_eq!(page.last_sent(method::LEARNER_MAP)["sort"], "path");
}

#[gpui::test]
fn you_say_you_know_an_area_and_take_it_back(cx: &mut TestAppContext) {
    let page = BrainMap::open_the_repo_map(cx);
    page.click("area-src/auth/", cx);
    let mut known = a_map();
    known["boxes"][0] = area("src/auth/", 4);
    page.harness.takod.set_reply(method::LEARNER_MAP, known);
    page.click("i-know-this", cx);
    let said = json!({"repo": API, "path": "src/auth/", "undo": false});
    assert_eq!(page.last_sent(method::LEARNER_KNOW), said);
    page.harness.takod.set_reply(method::LEARNER_MAP, a_map());
    page.click("undo", cx);
    assert_eq!(page.last_sent(method::LEARNER_KNOW)["undo"], true);
    assert!(page.shows("i-know-this", cx));
}

#[gpui::test]
fn it_says_why_it_cant_mark_an_area(cx: &mut TestAppContext) {
    let page = BrainMap::open_the_repo_map(cx);
    page.click("area-src/auth/", cx);
    let error = RpcError::new(code::INTERNAL_ERROR, "No space left on device");
    page.harness.takod.fail_with(method::LEARNER_KNOW, error);
    page.click("i-know-this", cx);
    assert!(page.shows("cant-mark", cx));
}

#[gpui::test]
fn it_says_when_it_cant_save_and_when_it_cant_count(cx: &mut TestAppContext) {
    let page = BrainMap::open_the_repo_map(cx);
    let mut map = a_map();
    map["cant_save"] = json!("No space left on device");
    page.harness.takod.set_reply(method::LEARNER_MAP, &map);
    page.click("view-graph", cx);
    page.click("view-repo-map", cx);
    assert!(page.shows("cant-save", cx));
    assert!(page.shows("boxes", cx));
    map["cant_save"] = Value::Null;
    map["counted"] = json!({"kind": "cant_count", "why": "git: not a repository"});
    page.harness.takod.set_reply(method::LEARNER_MAP, &map);
    page.click("view-graph", cx);
    page.click("view-repo-map", cx);
    assert!(page.shows("cant-count", cx));
    let before = page.harness.calls_to(method::LEARNER_MAP);
    page.click("read-the-map-again", cx);
    assert_eq!(page.harness.calls_to(method::LEARNER_MAP), before + 1);
}

#[gpui::test]
fn the_card_goes_under_the_boxes_in_a_narrow_window(cx: &mut TestAppContext) {
    let page = BrainMap::open_the_repo_map(cx);
    page.resize_to(NARROW, cx);
    page.click("area-src/auth/", cx);
    let boxes = page.left_of("boxes", cx);
    assert_eq!(page.left_of("area-card", cx), boxes);
    assert!(!page.shows("files-and-folders", cx));
}

#[gpui::test]
fn the_map_reads_again_when_you_learn(cx: &mut TestAppContext) {
    let page = BrainMap::open_the_repo_map(cx);
    let before = page.harness.calls_to(method::LEARNER_MAP);
    page.harness.takod.notify_app(method::LEARNER_CHANGED, None);
    cx.run_until_parked();
    assert_eq!(page.harness.calls_to(method::LEARNER_MAP), before + 1);
}
