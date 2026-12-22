use tako_protocol::terminal::TerminalColors;

use super::*;

#[gpui::test]
fn the_shell_shows_and_gets_the_keys_you_press(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "ls");
    press(&harness, "enter ctrl-c", cx);
    assert_eq!(typed(&harness, 4), "ls\r\u{3}");
    print(&harness, "README.md\r\n");
    wait_for_text(&harness, "README.md", cx);
}

#[gpui::test]
fn takos_own_shortcuts_dont_reach_the_shell(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    press(&harness, "cmd-k", cx);
    assert!(got_nothing(&harness));
}

#[gpui::test]
fn output_of_a_program_writes_nothing_back(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    cx.write_to_clipboard(ClipboardItem::new_string("mine".to_string()));
    print(
        &harness,
        "\u{1b}[6n\u{1b}[c\u{1b}]52;c;c3RvbGVu\u{7}\u{1b}]52;c;?\u{7}\u{1b}]10;?\u{7}done",
    );
    wait_for_text(&harness, "done", cx);
    assert!(got_nothing(&harness));
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("mine"));
}

#[gpui::test]
fn one_line_pastes_and_more_lines_ask_first(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    cx.write_to_clipboard(ClipboardItem::new_string("one".to_string()));
    press(&harness, "cmd-v", cx);
    assert_eq!(typed(&harness, 3), "one");

    cx.write_to_clipboard(ClipboardItem::new_string("a\nb\n".to_string()));
    press(&harness, "cmd-v", cx);
    wait_for(&harness, "paste-question", cx);
    assert!(got_nothing(&harness));
    harness.click("paste-cancel", cx);
    assert!(!harness.is_on_screen("paste-question", cx));
    assert!(got_nothing(&harness));

    press(&harness, "cmd-v", cx);
    wait_for(&harness, "paste-question", cx);
    press(&harness, "x", cx);
    harness.click("paste-confirm", cx);
    assert_eq!(typed(&harness, 4), "a\rb\r");
}

#[gpui::test]
fn escape_answers_a_paste_with_cancel(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    cx.write_to_clipboard(ClipboardItem::new_string("a\nb\n".to_string()));
    press(&harness, "cmd-v", cx);
    wait_for(&harness, "paste-question", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("paste-question", cx));
    assert!(got_nothing(&harness));
    press(&harness, "y", cx);
    assert_eq!(typed(&harness, 1), "y");
}

#[gpui::test]
fn the_pill_goes_back_to_the_end(cx: &mut TestAppContext) {
    let lines: String = (0..300).map(|line| format!("line {line}\r\n")).collect();
    let harness = open_with(&lines, &[terminal("1")], cx);
    wait_for_text(&harness, "line 299", cx);
    wait_until_gone(&harness, "go-to-the-end", cx);
    scroll(&harness, 400., cx);
    wait_for(&harness, "go-to-the-end", cx);
    assert!(!shown_text(&harness, cx).contains("line 299"));
    harness.click("go-to-the-end", cx);
    wait_for_text(&harness, "line 299", cx);
    wait_until_gone(&harness, "go-to-the-end", cx);
}

#[gpui::test]
fn a_new_window_size_reaches_takod(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    let attached_at = harness.connector.last_shell(|shell| shell.size);
    let window = harness.window(cx);
    let window = VisualTestContext::from_window(window.into(), cx);
    window.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(600.)));
    cx.run_until_parked();
    let sent = harness.takod.sent(method::TERMINAL_RESIZE).pop().unwrap();
    assert_eq!(sent["terminal"], "1");
    assert_ne!(sent["size"]["rows"], attached_at.rows);
}

#[gpui::test]
fn another_tab_closes_the_channel_and_coming_back_opens_one(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    harness.click("files-tab", cx);
    let tab = tab(&harness, cx);
    cx.read_entity(&tab, |tab, _| assert!(tab.picked_view().is_none()));
    assert_eq!(harness.connector.attaches.load(Ordering::SeqCst), 1);
    harness.click("terminal-tab-button", cx);
    wait_for_text(&harness, "api %", cx);
    assert_eq!(harness.connector.attaches.load(Ordering::SeqCst), 2);
}

#[gpui::test]
fn clear_asks_takod(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    press(&harness, "shift-cmd-k", cx);
    assert_eq!(harness.calls_to(method::TERMINAL_CLEAR), 1);
    assert!(got_nothing(&harness));
}

#[gpui::test]
fn takod_gets_the_colors_before_a_shell_opens(cx: &mut TestAppContext) {
    let harness = open_with("", &[], cx);
    let colors = harness.takod.sent(method::TERMINAL_SET_COLORS);
    let colors: Vec<TerminalColors> = colors
        .into_iter()
        .map(|colors| serde_json::from_value(colors).unwrap())
        .collect();
    assert_eq!(colors.len(), 1);
    assert_eq!(colors[0], cx.update(|cx| crate::theme::terminal_colors(cx)));
}
