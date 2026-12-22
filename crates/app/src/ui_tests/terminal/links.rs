use super::*;

fn set_link(address: &str, text: &str) -> String {
    format!("\u{1b}]8;;{address}\u{1b}\\{text}\u{1b}]8;;\u{1b}\\")
}

fn point_at(harness: &Harness, column: u16, row: u16, cx: &mut TestAppContext) -> Point<Pixels> {
    let at = place(harness, column, row, 0.5, cx);
    pointer(harness, cx).simulate_mouse_move(at, None, Modifiers::command());
    at
}

fn shown_address(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    let view = view(harness, cx);
    cx.read_entity(&view, |view, _| {
        view.shown_link().map(|link| link.address.clone())
    })
}

fn wait_for_address(harness: &Harness, address: &str, cx: &mut TestAppContext) {
    wait_until(address, cx, |cx| {
        shown_address(harness, cx).as_deref() == Some(address)
    });
}

fn click(harness: &Harness, at: Point<Pixels>, cx: &mut TestAppContext) {
    hold(harness, at, 1, Modifiers::command(), cx);
    let_go(harness, at, Modifiers::command(), cx);
}

fn settle(harness: &Harness, cx: &mut TestAppContext) {
    print(harness, "\r\nend of the check");
    wait_for_text(harness, "end of the check", cx);
}

fn open_link(address: &str, cx: &mut TestAppContext) -> (Harness, Point<Pixels>) {
    let harness = open_with(&set_link(address, "report"), &[terminal("1")], cx);
    wait_for_text(&harness, "report", cx);
    let at = point_at(&harness, 2, 0, cx);
    wait_until("the address", cx, |cx| {
        shown_address(&harness, cx).is_some()
    });
    (harness, at)
}

#[gpui::test]
fn cmd_shows_the_address_and_a_click_opens_it(cx: &mut TestAppContext) {
    let harness = open_with("see https://example.com/a for more", &[terminal("1")], cx);
    wait_for_text(&harness, "for more", cx);
    let at = place(&harness, 8, 0, 0.5, cx);
    pointer(&harness, cx).simulate_mouse_move(at, None, Modifiers::default());
    assert_eq!(shown_address(&harness, cx), None);
    pointer(&harness, cx).simulate_modifiers_change(Modifiers::command());
    wait_for_address(&harness, "https://example.com/a", cx);
    assert!(harness.is_on_screen("link-address", cx));
    click(&harness, at, cx);
    wait_until("the link", cx, |cx| cx.opened_url().is_some());
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));
    pointer(&harness, cx).simulate_modifiers_change(Modifiers::default());
    assert!(!harness.is_on_screen("link-address", cx));
    assert!(got_nothing(&harness));
}

#[gpui::test]
fn a_click_without_cmd_opens_nothing(cx: &mut TestAppContext) {
    let harness = open_with("https://example.com/a", &[terminal("1")], cx);
    wait_for_text(&harness, "example.com", cx);
    let at = place(&harness, 8, 0, 0.5, cx);
    hold(&harness, at, 1, Modifiers::default(), cx);
    let_go(&harness, at, Modifiers::default(), cx);
    settle(&harness, cx);
    assert_eq!(cx.opened_url(), None);
}

#[gpui::test]
fn a_mail_link_opens(cx: &mut TestAppContext) {
    let (harness, at) = open_link("mailto:me@example.com", cx);
    click(&harness, at, cx);
    wait_until("the link", cx, |cx| cx.opened_url().is_some());
    assert_eq!(cx.opened_url().as_deref(), Some("mailto:me@example.com"));
}

#[gpui::test]
fn other_links_show_and_dont_open(cx: &mut TestAppContext) {
    for address in [
        "file:///Applications/Calculator.app",
        "javascript:alert(1)",
        "ssh://example.com",
        "tako://open",
    ] {
        let (harness, at) = open_link(address, cx);
        assert!(harness.is_on_screen("link-address", cx));
        click(&harness, at, cx);
        settle(&harness, cx);
        assert_eq!(cx.opened_url(), None, "{address}");
    }
}

#[gpui::test]
fn what_opens_is_exactly_what_the_box_shows(cx: &mut TestAppContext) {
    for (address, real) in [
        ("https://ex\u{430}mple.com/", "https://xn--exmple-4nf.com/"),
        (
            "https://example.com/\u{202e}gpj.exe",
            "https://example.com/%E2%80%AEgpj.exe",
        ),
        ("https://example.com@evil.example/", "https://evil.example/"),
    ] {
        let (harness, at) = open_link(address, cx);
        assert_eq!(shown_address(&harness, cx).as_deref(), Some(real));
        click(&harness, at, cx);
        wait_until("the link", cx, |cx| {
            cx.opened_url().as_deref() == Some(real)
        });
    }
}

#[gpui::test]
fn a_link_that_changes_under_the_pointer_doesnt_open(cx: &mut TestAppContext) {
    let (harness, at) = open_link("https://example.com/safe", cx);
    hold(&harness, at, 1, Modifiers::command(), cx);
    print(
        &harness,
        &format!("\r{}", set_link("https://evil.example/", "report")),
    );
    wait_until("the box to go", cx, |cx| {
        shown_address(&harness, cx).is_none()
    });
    let_go(&harness, at, Modifiers::command(), cx);
    settle(&harness, cx);
    assert_eq!(cx.opened_url(), None);
}

#[gpui::test]
fn a_press_that_ends_somewhere_else_opens_nothing(cx: &mut TestAppContext) {
    let (harness, at) = open_link("https://example.com/", cx);
    let elsewhere = place(&harness, 30, 3, 0.5, cx);
    hold(&harness, at, 1, Modifiers::command(), cx);
    let_go(&harness, elsewhere, Modifiers::command(), cx);
    settle(&harness, cx);
    assert_eq!(cx.opened_url(), None);
}

#[gpui::test]
fn the_box_goes_away_when_the_pointer_or_the_window_does(cx: &mut TestAppContext) {
    let (harness, _) = open_link("https://example.com/", cx);
    point_at(&harness, 30, 3, cx);
    wait_until_gone(&harness, "link-address", cx);
    point_at(&harness, 2, 0, cx);
    wait_for(&harness, "link-address", cx);
    pointer(&harness, cx).deactivate_window();
    wait_until_gone(&harness, "link-address", cx);
}

#[gpui::test]
fn with_no_room_for_the_address_a_link_doesnt_open(cx: &mut TestAppContext) {
    let (harness, _) = open_link("https://example.com/", cx);
    pointer(&harness, cx).simulate_resize(gpui::size(px(1440.), px(180.)));
    cx.run_until_parked();
    let at = point_at(&harness, 3, 0, cx);
    wait_for_address(&harness, "https://example.com/", cx);
    assert!(!harness.is_on_screen("link-address", cx));
    click(&harness, at, cx);
    settle(&harness, cx);
    assert_eq!(cx.opened_url(), None);
}

#[gpui::test]
fn the_box_stays_inside_the_pane(cx: &mut TestAppContext) {
    let harness = open_with("", &[terminal("1")], cx);
    let view = view(&harness, cx);
    let size = cx.read_entity(&view, |view, _| view.size()).unwrap();
    let long = format!("https://example.com/{}", "a".repeat(1_900));
    let corner = format!(
        "\u{1b}[{};{}H{}",
        size.rows,
        size.columns - 5,
        set_link(&long, "report")
    );
    print(&harness, &corner);
    wait_for_text(&harness, "report", cx);
    point_at(&harness, size.columns - 3, size.rows - 1, cx);
    wait_for(&harness, "link-address", cx);
    let mut window = pointer(&harness, cx);
    let pane = window.debug_bounds("terminal-screen").unwrap();
    let shown = window.debug_bounds("link-address").unwrap();
    assert!(shown.left() >= pane.left() && shown.right() <= pane.right());
    assert!(shown.top() >= pane.top() && shown.bottom() <= pane.bottom());
}
