use super::*;

#[gpui::test]
fn a_tour_starts_a_session_in_the_repo(cx: &mut TestAppContext) {
    let page = BrainMap::open_the_repo_map(cx);
    page.click("area-src/auth/", cx);
    page.click("take-a-tour", cx);
    let text = page.new_session_text(cx);
    let start = "Give me a 5-minute tour of src/auth/ in api.";
    assert!(text.starts_with(start), "{text}");
}

#[gpui::test]
fn a_quiz_on_a_concept_starts_a_session(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    page.click("node-Retries", cx);
    page.click("quiz-me", cx);
    let text = page.new_session_text(cx);
    assert!(text.starts_with("Quiz me on Retries"), "{text}");
}

#[gpui::test]
fn the_palette_starts_a_tour_of_a_code_area(cx: &mut TestAppContext) {
    let page = BrainMap::open(cx);
    page.press("cmd-k", cx);
    page.type_text("fetch", cx);
    assert!(page.asked_with(method::LEARNER_GRAPH, "search", "fetch"));
    page.click("palette-area-github.com/acme/api-src/fetch.ts", cx);
    let text = page.new_session_text(cx);
    assert!(text.contains("tour of src/fetch.ts in api"), "{text}");
}
