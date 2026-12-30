use std::cell::RefCell;
use std::rc::Rc;

use futures::FutureExt;
use gpui::{
    AnyWindowHandle, AppContext, Bounds, Entity, Pixels, VisualTestAppContext, WindowBounds,
    WindowOptions, point, px, size,
};
use gpui_platform::current_platform;
use objc2::rc::Retained;
use objc2::{ClassType, MainThreadMarker, class};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSPanel, NSView, NSWindow};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::guard::{end_the_test_on, ways_to_come_to_the_front, ways_to_show_a_window};
use crate::probe::{self, Arrived, Probe};

const OFF_EVERY_SCREEN: Pixels = px(-10_000.);
const HEIGHT: Pixels = px(400.);

pub struct HiddenWindow {
    cx: VisualTestAppContext,
    handle: AnyWindowHandle,
    probe: Entity<Probe>,
    pub view: Retained<NSView>,
}

fn make_showing_impossible(main_thread: MainThreadMarker) {
    for class in [
        NSWindow::class(),
        NSPanel::class(),
        class!(GPUIWindow),
        class!(GPUIPanel),
    ] {
        end_the_test_on(class, &ways_to_show_a_window());
    }
    end_the_test_on(NSApplication::class(), &ways_to_come_to_the_front());
    let app = NSApplication::sharedApplication(main_thread);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    assert_eq!(
        app.activationPolicy(),
        NSApplicationActivationPolicy::Prohibited
    );
}

fn hidden() -> WindowOptions {
    let place = point(OFF_EVERY_SCREEN, OFF_EVERY_SCREEN);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            place,
            size(px(600.), HEIGHT),
        ))),
        titlebar: None,
        focus: false,
        show: false,
        ..WindowOptions::default()
    }
}

impl HiddenWindow {
    pub fn open() -> HiddenWindow {
        let main_thread = MainThreadMarker::new().expect("AppKit needs the main thread");
        make_showing_impossible(main_thread);
        let for_a_real_window = false;
        let mut cx = VisualTestAppContext::new(current_platform(for_a_real_window));
        cx.update(probe::bind_keys);
        let opened = Rc::new(RefCell::new(None));
        let opening = cx.update(|cx| {
            let opened = Rc::clone(&opened);
            cx.open_window(hidden(), move |window, cx| {
                let probe = cx.new(|cx| Probe::new(window, cx));
                *opened.borrow_mut() = Some(probe.clone());
                probe
            })
        });
        cx.run_until_parked();
        let handle = opening.now_or_never().unwrap().unwrap().into();
        let probe = opened.take().unwrap();
        let view = view_of(handle, &mut cx);
        let window = HiddenWindow {
            cx,
            handle,
            probe,
            view,
        };
        window.assert_hidden();
        window
    }

    pub fn height(&self) -> Pixels {
        HEIGHT
    }

    pub fn is_on_a_us_keyboard(&self) -> bool {
        let layout = self.cx.read(|cx| cx.keyboard_layout().id().to_string());
        ["com.apple.keylayout.US", "com.apple.keylayout.ABC"].contains(&layout.as_str())
    }

    pub fn after(&mut self, act: impl FnOnce(&NSView)) -> Vec<Arrived> {
        act(&self.view);
        self.cx.run_until_parked();
        self.assert_hidden();
        let arrived = self.cx.update(|cx| {
            self.probe
                .update(cx, |probe, _| std::mem::take(&mut probe.arrived))
        });
        self.draw();
        arrived
    }

    fn draw(&mut self) {
        self.cx
            .update_window(self.handle, |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
    }

    fn assert_hidden(&self) {
        let window = self.view.window().unwrap();
        assert!(!window.isVisible());
        assert!(!window.isKeyWindow());
    }
}

fn view_of(handle: AnyWindowHandle, cx: &mut VisualTestAppContext) -> Retained<NSView> {
    cx.update_window(handle, |_, window, _| {
        let handle = HasWindowHandle::window_handle(window).unwrap();
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            panic!("not a macOS window");
        };
        unsafe { Retained::retain(handle.ns_view.as_ptr().cast::<NSView>()) }.unwrap()
    })
    .unwrap()
}
