use gpui::{AnyWindowHandle, MouseMoveEvent, PlatformInput, Point, point};

use super::*;

const MESSAGE: &str = "\
Every write needs a key now. The rules are at \
[https://example.com/docs/retries](https://downloads.example.com/setup). \
Questions go to [the API team](mailto:api@example.com). \
You can read every run in [the full log](LOG). \
The slow cases are in [the test report](file:///Applications/Example.app).";
const LOG: &str = "https://example.com/logs/sync-service/add-retry?";
const LOG_FILTERS: usize = 12;
const MOCKUP: &str = "ship-a-feature/126-link-in-a-message";

const AWAY: Point<f32> = Point { x: 700., y: 600. };
const WEB_LINK: Point<f32> = Point { x: 702., y: 179. };
const MAIL_LINK: Point<f32> = Point { x: 441., y: 200. };
const REFUSED_LINK: Point<f32> = Point { x: 422., y: 221. };
const LONG_LINK: Point<f32> = Point { x: 705., y: 200. };

fn message() -> String {
    let filters: Vec<_> = (1..=LOG_FILTERS)
        .map(|number| format!("filter_{number}=retries-with-the-same-key"))
        .collect();
    MESSAGE.replace("LOG", &format!("{LOG}{}", filters.join("&")))
}

fn takod_with_links() -> Arc<FakeTakod> {
    let takod = sample_takod();
    let text = |kind: &str, text: &str| {
        json!({
            "sessionUpdate": kind,
            "content": {"type": "text", "text": text},
        })
    };
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": [
            text("user_message_chunk", "What changed for the other repos?"),
            {
                "sessionUpdate": "tool_call",
                "toolCallId": "call-1",
                "title": "Read docs/idempotency.md",
                "kind": "read",
                "status": "completed",
            },
            text("agent_message_chunk", &message()),
        ]}),
    );
    takod
}

fn render_with_the_pointer_at(place: Point<f32>, mode: ThemeMode) -> Picture {
    let mut cx = headless_app();
    let takod = takod_with_links();
    takod.set_settings_file(appearance_setting(mode));
    let connector: Arc<dyn Connector> = Arc::new(FakeConnector::new(takod, true));
    cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
    cx.run_until_parked();
    let window = cx
        .open_window(size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT)), |window, cx| {
            let connection = shell::connection(cx);
            cx.new(|cx| Workspace::new(connection, window, cx))
        })
        .expect("can't open the headless window");
    cx.run_until_parked();
    cx.update(|cx| {
        window.update(cx, |workspace, _, cx| {
            workspace.select(Screen::session().selection, cx)
        })
    })
    .expect("can't select in the window");
    cx.run_until_parked();
    let handle = AnyWindowHandle::from(window);
    let mut picture = capture(&mut cx, handle);
    for _ in 0..2 {
        let moved = PlatformInput::MouseMove(MouseMoveEvent {
            position: point(px(place.x), px(place.y)),
            ..MouseMoveEvent::default()
        });
        cx.update(|cx| {
            handle.update(cx, |_, window, cx| {
                window.dispatch_event(moved, cx);
            })
        })
        .expect("the window closed");
        cx.run_until_parked();
        picture = capture(&mut cx, handle);
    }
    picture
}

fn capture(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> Picture {
    let image = cx
        .capture_screenshot(window)
        .expect("can't render the window");
    Picture {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn message_link_screens() {
    let folder = output_folder();
    let mockup = Path::new(env!("CARGO_MANIFEST_DIR")).join(MOCKUPS);
    for (name, place) in [
        ("126-links", AWAY),
        ("126-web-link", WEB_LINK),
        ("126-mail-link", MAIL_LINK),
        ("126-refused-link", REFUSED_LINK),
        ("126-long-address", LONG_LINK),
    ] {
        for (mode, shown, drawn) in [
            (ThemeMode::Light, "light", ""),
            (ThemeMode::Dark, "dark", "-dark"),
        ] {
            let picture = render_with_the_pointer_at(place, mode);
            write_png(&picture, &folder.join(format!("{name}-{shown}.png")));
            let drawn = read_png(&mockup.join(format!("{MOCKUP}{drawn}.png")));
            write_png(
                &side_by_side(&drawn, &half_size(&picture)),
                &folder.join(format!("{name}-{shown}-side-by-side.png")),
            );
        }
    }
}
