use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use gpui::{Bounds, Modifiers, Pixels, TestAppContext, VisualTestContext, WindowHandle, px, size};
use tako_protocol::types::SessionId;

use crate::real_takod::RealTakod;
use crate::shell;
use crate::workspace::{Selection, Workspace};

const LONGEST_WAIT: Duration = Duration::from_secs(120);

pub struct RealWindow {
    pub handle: WindowHandle<Workspace>,
}

impl RealWindow {
    pub fn open(takod: &RealTakod, session: SessionId, cx: &mut TestAppContext) -> RealWindow {
        cx.executor().allow_parking();
        cx.update(|cx| shell::start(takod.connector(), Rc::new(|_| {}), cx));
        wait_until("the list of sessions", cx, |cx| {
            cx.update(|cx| shell::connection(cx).read(cx).sessions_loaded())
        });
        let handle = cx.update(|cx| shell::window(cx)).unwrap();
        VisualTestContext::from_window(handle.into(), cx)
            .simulate_resize(size(px(1_440.), px(900.)));
        handle
            .update(cx, |workspace, _, cx| {
                workspace.select(Selection::Session(session), cx)
            })
            .unwrap();
        RealWindow { handle }
    }

    pub fn bounds(
        &self,
        selector: &'static str,
        cx: &mut TestAppContext,
    ) -> Option<Bounds<Pixels>> {
        VisualTestContext::from_window(self.handle.into(), cx).debug_bounds(selector)
    }

    pub fn wait_for(&self, selector: &'static str, cx: &mut TestAppContext) {
        wait_until(selector, cx, |cx| self.bounds(selector, cx).is_some());
    }

    pub fn click(&self, selector: &'static str, cx: &mut TestAppContext) {
        self.wait_for(selector, cx);
        let bounds = self.bounds(selector, cx).unwrap();
        let mut window = VisualTestContext::from_window(self.handle.into(), cx);
        window.simulate_click(bounds.center(), Modifiers::none());
        cx.run_until_parked();
    }
}

#[track_caller]
pub fn wait_until(
    what: &str,
    cx: &mut TestAppContext,
    mut is_done: impl FnMut(&mut TestAppContext) -> bool,
) {
    let started = Instant::now();
    loop {
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        if is_done(cx) {
            return;
        }
        assert!(started.elapsed() < LONGEST_WAIT, "{what} didn't happen");
        thread::sleep(Duration::from_millis(5));
    }
}
