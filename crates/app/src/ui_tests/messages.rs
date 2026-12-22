use std::sync::Arc;

use gpui::{
    Bounds, Image, ImageFormat, ImageSource, Modifiers, MouseButton, Pixels, TestAppContext,
    VisualTestContext, point, px,
};
use serde_json::json;
use tako_protocol::method;
use tako_testkit::FakeTakod;

use super::{API_FOLDER, Harness, api_session, listed_arm, open_api_session, ready_agent, session};

const WEB_LINK: &str = "[report](https://example.com/a)";
const FILE_LINK: &str = "[report](file:///Applications/Example.app)";
const IMAGE: &str = "![A red dot](data:image/png,dot)";
const BUTTONS: [MouseButton; 2] = [MouseButton::Left, MouseButton::Middle];
const FROM_THE_LEFT: Pixels = px(12.);
const HALF_A_LINE: Pixels = px(8.);

impl Harness {
    fn with_a_first_message(text: &str, cx: &mut TestAppContext) -> Harness {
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

    fn arm_says(&self, text: &str, cx: &mut TestAppContext) {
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
