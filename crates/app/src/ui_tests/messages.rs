use std::sync::Arc;

use gpui::{
    Bounds, Image, ImageFormat, ImageSource, Modifiers, MouseButton, Pixels, Point, ScrollDelta,
    ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};
use serde_json::json;
use tako_protocol::method;
use tako_testkit::FakeTakod;

use super::buttons::press;
use super::{API_FOLDER, Harness, api_session, listed_arm, open_api_session, ready_agent, session};

const WEB_LINK: &str = "[report](https://example.com/a)";
const FILE_LINK: &str = "[report](file:///Applications/Example.app)";
const IMAGE: &str = "![A red dot](data:image/png,dot)";
const BUTTONS: [MouseButton; 2] = [MouseButton::Left, MouseButton::Middle];
const FROM_THE_LEFT: Pixels = px(12.);
const THE_MESSAGE: &str = "entry-3";
const HALF_A_LINE: Pixels = px(8.);

impl Harness {
    pub(super) fn with_a_first_message(text: &str, cx: &mut TestAppContext) -> Harness {
        let takod = FakeTakod::new();
        takod.set_sessions(vec![session("api", API_FOLDER)]);
        takod.set_reply(
            method::AGENT_LIST,
            json!({"agents": [ready_agent("claude-code")]}),
        );
        let mut asked = api_session(Vec::new());
        asked["first_message"] = json!({"text": text, "removed": 0});
        takod.set_reply(method::SESSION_GET, asked);
        let harness = Harness::start_with(cx, takod, true);
        harness.click("session-api", cx);
        harness
    }

    pub(super) fn arm_says(&self, text: &str, cx: &mut TestAppContext) {
        self.takod.notify_app(
            method::ARM_UPDATE,
            Some(json!({
                "arm": "codex-1",
                "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "messageId": text,
                    "content": {"type": "text", "text": text},
                },
            })),
        );
        cx.run_until_parked();
    }

    fn move_the_mouse_to(&self, place: Point<Pixels>, cx: &mut TestAppContext) {
        let mut window = VisualTestContext::from_window(self.window(cx).into(), cx);
        for _ in 0..2 {
            window.simulate_mouse_move(place, None, Modifiers::default());
            window.run_until_parked();
        }
    }

    fn bounds_of(&self, selector: &'static str, cx: &mut TestAppContext) -> Bounds<Pixels> {
        VisualTestContext::from_window(self.window(cx).into(), cx)
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("nothing on screen is named {selector}"))
    }

    fn point_at_the_link(&self, cx: &mut TestAppContext) -> Point<Pixels> {
        let bounds = self.bounds_of(THE_MESSAGE, cx);
        let on_the_link = point(bounds.left() + FROM_THE_LEFT, bounds.bottom() - HALF_A_LINE);
        self.move_the_mouse_to(on_the_link, cx);
        on_the_link
    }

    fn opened_from(
        &self,
        selector: &'static str,
        line: impl Fn(Bounds<Pixels>) -> Pixels,
        button: MouseButton,
        cx: &mut TestAppContext,
    ) -> Option<String> {
        let mut window = VisualTestContext::from_window(self.window(cx).into(), cx);
        let bounds = window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("nothing on screen is named {selector}"));
        let place = point(bounds.left() + FROM_THE_LEFT, line(bounds));
        window.simulate_mouse_down(place, button, Modifiers::default());
        window.simulate_mouse_up(place, button, Modifiers::default());
        window.opened_url()
    }
}

fn image_loads(cx: &mut TestAppContext) -> bool {
    let image = Image::from_bytes(ImageFormat::Png, b"dot".to_vec());
    let source = ImageSource::from(Arc::new(image));
    cx.read(|cx| source.is_asset_cached(cx))
}

fn first_line(bounds: Bounds<Pixels>) -> Pixels {
    bounds.top() + HALF_A_LINE
}

#[gpui::test]
fn only_web_and_mail_links_open_in_the_thread(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    harness.arm_says("Look at these.", cx);
    harness.arm_says(FILE_LINK, cx);
    harness.arm_says(WEB_LINK, cx);
    for button in BUTTONS {
        let opened = harness.opened_from("entry-3", first_line, button, cx);
        assert_eq!(opened, None);
    }
    for button in BUTTONS {
        cx.update(|cx| cx.open_url(""));
        let opened = harness.opened_from("entry-4", first_line, button, cx);
        assert_eq!(opened.as_deref(), Some("https://example.com/a"));
    }
}

#[gpui::test]
fn links_in_the_first_message_are_plain_text(cx: &mut TestAppContext) {
    for link in [FILE_LINK, WEB_LINK, "https://example.com/a"] {
        let text =
            format!("**It failed.**\n\n{link}\n\nLog (last 1 lines):\n```text\n{link}\n```\n");
        let harness = Harness::with_a_first_message(&text, cx);
        for button in BUTTONS {
            for view in ["message-facts", "log-lines"] {
                let opened = harness.opened_from(view, first_line, button, cx);
                assert_eq!(opened, None, "{link} in {view}");
            }
        }
    }
}

#[gpui::test]
fn images_dont_load_in_any_message(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    harness.arm_says(IMAGE, cx);
    assert!(!image_loads(cx));
    let text = format!("**It failed.**\n\n{IMAGE}\n\nLog (last 1 lines):\n```text\n{IMAGE}\n```\n");
    let harness = Harness::with_a_first_message(&text, cx);
    assert!(harness.is_on_screen("message-facts", cx));
    assert!(harness.is_on_screen("log-lines", cx));
    assert!(!image_loads(cx));
}

fn session_with(message: &str, cx: &mut TestAppContext) -> Harness {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    harness.arm_says("Look at these.", cx);
    harness.arm_says(message, cx);
    harness
}

#[gpui::test]
fn the_box_shows_the_real_address_of_a_link(cx: &mut TestAppContext) {
    let links = [
        (
            "[https://example.com/docs](https://downloads.example.com/setup)",
            "address https://downloads.example.com/setup",
        ),
        (
            "[report](https://bank.example@example.com/a)",
            "address https://example.com/a",
        ),
        (
            "[report](https://b\u{fc}cher.example/)",
            "address https://xn--bcher-kva.example/",
        ),
        (
            "[report](https://example.com/\u{202e}gpj.exe)",
            "address https://example.com/%E2%80%AEgpj.exe",
        ),
        (
            "[report](mailto:me@example.com)",
            "address mailto:me@example.com",
        ),
        (FILE_LINK, "address file:///Applications/Example.app"),
        (
            "<a href=\"https://example.com/a\">report</a>",
            "address https://example.com/a",
        ),
    ];
    for (link, address) in links {
        let harness = session_with(link, cx);
        assert!(!harness.is_on_screen(address, cx), "{link}");
        harness.point_at_the_link(cx);
        assert!(harness.is_on_screen(address, cx), "{link}");
    }
}

#[gpui::test]
fn the_box_goes_when_the_mouse_leaves_the_link(cx: &mut TestAppContext) {
    let harness = session_with(WEB_LINK, cx);
    harness.point_at_the_link(cx);
    assert!(harness.is_on_screen("address https://example.com/a", cx));
    harness.move_the_mouse_to(point(px(2.), px(2.)), cx);
    assert!(!harness.is_on_screen("address https://example.com/a", cx));
}

#[gpui::test]
fn the_box_goes_when_the_link_scrolls_away(cx: &mut TestAppContext) {
    let more = "\n\nMore text.".repeat(80);
    let harness = session_with(&format!("{more}\n\n{WEB_LINK}"), cx);
    let on_the_link = harness.point_at_the_link(cx);
    assert!(harness.is_on_screen("address https://example.com/a", cx));
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.simulate_event(ScrollEvent {
        position: on_the_link,
        delta: ScrollDelta::Pixels(point(px(0.), px(200.))),
        ..ScrollEvent::default()
    });
    window.run_until_parked();
    assert!(!harness.is_on_screen("address https://example.com/a", cx));
}

#[gpui::test]
fn the_box_stays_in_the_window(cx: &mut TestAppContext) {
    let address: &'static str =
        Box::leak(format!("address https://example.com/{}", "a".repeat(400)).into_boxed_str());
    let link = format!("[report]({})", &address["address ".len()..]);
    let harness = session_with(&link, cx);
    for (width, height) in [(900., 700.), (900., 400.), (1440., 900.)] {
        let area = size(px(width), px(height));
        VisualTestContext::from_window(harness.window(cx).into(), cx).simulate_resize(area);
        harness.point_at_the_link(cx);
        let shown = harness.bounds_of(address, cx);
        assert!(shown.left() >= px(0.) && shown.top() >= px(0.));
        assert!(shown.right() <= area.width && shown.bottom() <= area.height);
    }
}

#[gpui::test]
fn a_link_inside_the_message_has_no_box(cx: &mut TestAppContext) {
    let harness = session_with("[later](#later) [report](https://example.com/a)", cx);
    let on_the_first_link = harness.point_at_the_link(cx);
    assert!(!harness.is_on_screen("address #later", cx));
    let on_the_second_link = on_the_first_link + point(px(40.), px(0.));
    harness.move_the_mouse_to(on_the_second_link, cx);
    assert!(harness.is_on_screen("address https://example.com/a", cx));
}

#[gpui::test]
fn tab_stops_at_each_link_and_enter_opens_it(cx: &mut TestAppContext) {
    let links = "[one](https://example.com/1) [two](https://example.com/2)";
    let harness = session_with(links, cx);
    harness.click("composer-input", cx);
    for (keys, address) in [
        ("shift-tab enter", "https://example.com/2"),
        ("shift-tab enter", "https://example.com/1"),
        ("tab enter", "https://example.com/2"),
    ] {
        press(&harness, keys, cx);
        assert_eq!(cx.opened_url().as_deref(), Some(address));
    }
}

#[gpui::test]
fn enter_opens_only_web_and_mail_links(cx: &mut TestAppContext) {
    let harness = session_with(&format!("{WEB_LINK} {FILE_LINK}"), cx);
    harness.click("composer-input", cx);
    press(&harness, "shift-tab enter", cx);
    assert_eq!(cx.opened_url(), None);
    press(&harness, "shift-tab enter", cx);
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));
}
