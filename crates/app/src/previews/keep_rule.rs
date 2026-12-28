use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, Point, point};
use tako_protocol::storage::RepoId;
use tako_protocol::{Takod, code};

use super::copy_text::drag;
use super::*;
use crate::keep_rule::{Line, Under};

const MOCKUP: &str = "ship-a-feature/240-keep-a-rule.png";
const RULE: &str = "A write must never go out twice.";
const SYNC: &str = "github.com/acme/sync-service";
const WEB: &str = "github.com/acme/web";
const KEEP_IT: Point<f32> = Point { x: 341., y: 229. };
const REPO: Point<f32> = Point { x: 744., y: 229. };
const REPLY: (Point<f32>, Point<f32>) = (Point { x: 420., y: 179. }, Point { x: 640., y: 200. });

struct Look {
    name: &'static str,
    rule: &'static str,
    refusal: Option<RpcError>,
    click: Option<Point<f32>>,
}

fn takod(look: &Look, mode: ThemeMode) -> Arc<FakeTakod> {
    let takod = sample_takod();
    let mut session = takod
        .get_session(&SessionId(SAMPLE_SESSION.to_string()))
        .expect("no sample session");
    session.repos = serde_json::from_value(json!([
        {"repo": SYNC, "folder": sample_folder("sync-service")},
        {"repo": WEB, "folder": sample_folder("web")},
    ]))
    .expect("the repos don't parse");
    takod.set_reply(method::SESSION_GET, session);
    let file = "/Users/example/.tako/repos/sync-service/knowledge.md";
    takod.set_reply(
        method::BUSINESS_KNOWLEDGE_KEEP,
        json!({"rule": look.rule, "file": file}),
    );
    if let Some(error) = &look.refusal {
        takod.fail_with(method::BUSINESS_KNOWLEDGE_KEEP, error.clone());
    }
    takod.set_settings_file(appearance_setting(mode));
    takod
}

fn press(button: MouseButton, at: Point<f32>) -> [PlatformInput; 2] {
    let position = point(px(at.x), px(at.y));
    [
        PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            click_count: 1,
            ..MouseDownEvent::default()
        }),
        PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            click_count: 1,
            ..MouseUpEvent::default()
        }),
    ]
}

fn send(
    inputs: impl IntoIterator<Item = PlatformInput>,
    window: AnyWindowHandle,
    cx: &mut HeadlessAppContext,
) {
    for input in inputs {
        cx.update(|cx| {
            window.update(cx, |_, window, cx| {
                window.dispatch_event(input, cx);
            })
        })
        .expect("the window closed");
        cx.run_until_parked();
        picture_of(cx, window);
    }
}

fn open(look: &Look, mode: ThemeMode, cx: &mut HeadlessAppContext) -> WindowHandle<Workspace> {
    let connector = Arc::new(FakeConnector::new(takod(look, mode), true));
    let window = open_workspace(connector, cx);
    change_workspace(window, cx, |workspace, _, cx| {
        workspace.select(Screen::session().selection, cx)
    });
    window
}

fn render_card(look: &Look, mode: ThemeMode) -> Picture {
    let mut cx = headless_app();
    let window = open(look, mode, &mut cx);
    let rule = look.rule.to_string();
    change_workspace(window, &mut cx, |workspace, window, cx| {
        let prompt = Under::Line(Line::Entry(ArmId("reader".to_string()), 0));
        let session = SessionId(SAMPLE_SESSION.to_string());
        let repo = RepoId(SYNC.to_string());
        let card = workspace.session_view().read(cx).keep_rule().clone();
        card.update(cx, |card, cx| {
            card.ask(session, prompt, rule, repo, window, cx)
        });
    });
    picture_of(&mut cx, window.into());
    if let Some(at) = look.click {
        send(press(MouseButton::Left, at), window.into(), &mut cx);
    }
    picture_of(&mut cx, window.into())
}

fn render_menu(mode: ThemeMode) -> Picture {
    let mut cx = headless_app();
    let window = open(&asks(), mode, &mut cx);
    picture_of(&mut cx, window.into());
    send(drag(REPLY), window.into(), &mut cx);
    send(press(MouseButton::Right, REPLY.0), window.into(), &mut cx);
    picture_of(&mut cx, window.into())
}

fn asks() -> Look {
    Look {
        name: "240-asks",
        rule: RULE,
        refusal: None,
        click: None,
    }
}

fn save(name: &str, render: impl Fn(ThemeMode) -> Picture) {
    let (light, dark) = (render(ThemeMode::Light), render(ThemeMode::Dark));
    write_pictures(name, MOCKUP, &light, &dark, &output_folder());
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn keep_rule_screens() {
    let has_a_secret = RpcError::new(code::HAS_A_SECRET, "This line has a secret.");
    let disk_is_full = "tako can't save the rule: No space left on device.";
    let looks = [
        asks(),
        Look {
            name: "240-two-repos",
            click: Some(REPO),
            ..asks()
        },
        Look {
            name: "240-kept",
            click: Some(KEEP_IT),
            ..asks()
        },
        Look {
            name: "240-has-a-secret",
            rule: "Staging must always use password=ab12cd34",
            refusal: Some(has_a_secret),
            click: Some(KEEP_IT),
        },
        Look {
            name: "240-cant-save",
            refusal: Some(RpcError::internal(disk_is_full)),
            click: Some(KEEP_IT),
            ..asks()
        },
    ];
    for look in &looks {
        save(look.name, |mode| render_card(look, mode));
    }
    save("240-menu", render_menu);
}
