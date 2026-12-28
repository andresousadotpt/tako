use gpui::{
    AnyWindowHandle, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput,
    Point, point,
};

use super::*;

const REPLY: (Point<f32>, Point<f32>) = (Point { x: 420., y: 179. }, Point { x: 640., y: 200. });
const MESSAGE: (Point<f32>, Point<f32>) = (Point { x: 460., y: 300. }, Point { x: 900., y: 520. });

pub(super) fn drag((from, to): (Point<f32>, Point<f32>)) -> [PlatformInput; 3] {
    let place = |at: Point<f32>| point(px(at.x), px(at.y));
    [
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: place(from),
            click_count: 1,
            ..MouseDownEvent::default()
        }),
        PlatformInput::MouseMove(MouseMoveEvent {
            position: place(to),
            pressed_button: Some(MouseButton::Left),
            ..MouseMoveEvent::default()
        }),
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: place(to),
            click_count: 1,
            ..MouseUpEvent::default()
        }),
    ]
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

pub(super) fn render_after_drag(
    takod: Arc<FakeTakod>,
    selection: Selection,
    text: (Point<f32>, Point<f32>),
    mode: ThemeMode,
) -> Picture {
    let mut cx = headless_app();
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
    cx.update(|cx| window.update(cx, |workspace, _, cx| workspace.select(selection, cx)))
        .expect("can't select in the window");
    cx.run_until_parked();
    let handle = AnyWindowHandle::from(window);
    capture(&mut cx, handle);
    for input in drag(text) {
        cx.update(|cx| {
            handle.update(cx, |_, window, cx| {
                window.dispatch_event(input, cx);
            })
        })
        .expect("the window closed");
        cx.run_until_parked();
        capture(&mut cx, handle);
    }
    capture(&mut cx, handle)
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn selected_text_screens() {
    let folder = output_folder();
    for (mode, shown) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        let reply = render_after_drag(sample_takod(), Screen::session().selection, REPLY, mode);
        write_png(&reply, &folder.join(format!("selected-reply-{shown}.png")));
        let message = render_after_drag(asked_with_a_short_log(), asked_session(), MESSAGE, mode);
        write_png(
            &message,
            &folder.join(format!("selected-first-message-{shown}.png")),
        );
    }
}
