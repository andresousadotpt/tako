use super::*;

fn open_with_voiceover(output: &str, cx: &mut TestAppContext) -> Harness {
    let harness = open_with(output, &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    pointer(&harness, cx).simulate_accessibility_activation();
    harness.click("terminal-screen", cx);
    harness
}

fn tree(harness: &Harness, cx: &mut TestAppContext) -> Value {
    let json = pointer(harness, cx).update(|window, _| window.debug_a11y_tree_json());
    serde_json::from_str(&json.expect("no tree for VoiceOver")).unwrap()
}

fn told<'a>(tree: &'a Value, element: &str, role: &str) -> Vec<&'a Value> {
    let element = format!("Name(\"{element}\")");
    tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .filter(|node| node["element_id"] == element.as_str())
        .map(|node| &node["aria"])
        .filter(|told| told["role"] == role)
        .collect()
}

fn wait_for_row(harness: &Harness, row: &str, cx: &mut TestAppContext) {
    wait_until(row, cx, |cx| {
        let shown = tree(harness, cx);
        let rows = told(&shown, "terminal-screen", "TextRun");
        rows.iter().any(|told| told["value"] == row)
    });
}

#[gpui::test]
fn voiceover_gets_the_rows_on_screen(cx: &mut TestAppContext) {
    let harness = open_with_voiceover("ready\r\napi % ", cx);
    wait_for_row(&harness, "ready\n", cx);
    wait_for_row(&harness, "api % \n", cx);
    let shown = tree(&harness, cx);
    let terminals = told(&shown, "terminal-screen", "Terminal");
    assert_eq!(terminals.len(), 1);
    assert_eq!(terminals[0]["label"], "Terminal");

    print(&harness, "make");
    wait_for_row(&harness, "api % make\n", cx);
}

#[gpui::test]
fn nothing_is_read_without_voiceover(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    let tree = pointer(&harness, cx).update(|window, _| window.debug_a11y_tree_json());
    assert_eq!(tree, None);
}
