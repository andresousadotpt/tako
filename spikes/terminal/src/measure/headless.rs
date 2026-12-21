use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use gpui::{AnyWindowHandle, AppContext, HeadlessAppContext, Keystroke};

use crate::core::{CoreKind, TerminalCore};
use crate::grid_view::{GridView, SharedScreen, grid_pixels, load_font};
use crate::screen::{GridSize, Screen};
use crate::shell::{PROMPT, Shell};

const QUEUED_CHUNKS: usize = 16;
const ANSWER_LIMIT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(150);

pub struct DrawTimes {
    pub layout: Duration,
    pub gpu: Duration,
}

pub struct HeadlessTerminal {
    pub screen: SharedScreen,
    core: Box<dyn TerminalCore>,
    shell: Rc<Shell>,
    output: Receiver<Vec<u8>>,
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
}

impl HeadlessTerminal {
    pub fn start(kind: CoreKind, size: GridSize) -> Result<Self> {
        let (sender, output) = sync_channel(QUEUED_CHUNKS);
        let shell = Rc::new(Shell::start(size, move |chunk| sender.send(chunk).is_ok())?);
        let screen = Rc::new(RefCell::new(Screen::new(size)));
        let mut cx = HeadlessAppContext::with_platform(
            Arc::new(gpui_platform_apple::AppleTextSystem::new()),
            Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        let pixels = cx.update(|cx| {
            load_font(cx);
            grid_pixels(size, cx)
        });
        let window = cx.open_window(pixels, |window, cx| {
            let keys = shell.clone();
            let on_key = Rc::new(move |text: &str| keys.send(text.as_bytes()));
            let on_paint = Rc::new(|_: &Screen, _: &mut gpui::Window| {});
            cx.new(|cx| GridView::new(screen.clone(), on_key, on_paint, window, cx))
        })?;
        let mut terminal = Self {
            screen,
            core: kind.create(size)?,
            shell,
            output,
            cx,
            window: window.into(),
        };
        terminal.wait_until(|screen| screen.text().contains(PROMPT))?;
        terminal.settle();
        terminal.draw()?;
        Ok(terminal)
    }

    pub fn send(&self, text: &str) {
        self.shell.send(text.as_bytes());
    }

    pub fn press(&mut self, key: &'static str) -> Result<()> {
        let keystroke = Keystroke::parse(key)?;
        self.cx.update_window(self.window, |_, window, cx| {
            window.dispatch_keystroke(keystroke, cx);
        })
    }

    pub fn next_chunk(&self, limit: Duration) -> Option<Vec<u8>> {
        self.output.recv_timeout(limit).ok()
    }

    pub fn feed(&mut self, chunk: &[u8]) {
        self.core.feed(chunk);
        let replies = self.core.take_replies();
        if !replies.is_empty() {
            self.shell.send(&replies);
        }
    }

    pub fn refresh(&mut self) {
        self.core.refresh(&mut self.screen.borrow_mut());
    }

    pub fn wait_until(&mut self, is_ready: impl Fn(&Screen) -> bool) -> Result<()> {
        let deadline = Instant::now() + ANSWER_LIMIT;
        while !is_ready(&self.screen.borrow()) {
            let left = deadline.saturating_duration_since(Instant::now());
            let chunk = self.next_chunk(left).with_context(|| {
                format!(
                    "no answer in time. Screen:\n{}",
                    self.screen.borrow().text()
                )
            })?;
            self.feed(&chunk);
            self.refresh();
        }
        Ok(())
    }

    pub fn settle(&mut self) {
        self.settle_for(QUIET);
    }

    pub fn settle_for(&mut self, quiet: Duration) {
        while let Some(chunk) = self.next_chunk(quiet) {
            self.feed(&chunk);
        }
        self.refresh();
    }

    pub fn run_for(&mut self, time: Duration) {
        let deadline = Instant::now() + time;
        while let Some(chunk) = self.next_chunk(deadline.saturating_duration_since(Instant::now()))
        {
            self.feed(&chunk);
        }
        self.refresh();
    }

    pub fn draw(&mut self) -> Result<DrawTimes> {
        let started = Instant::now();
        self.cx.update_window(self.window, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })?;
        let laid_out = Instant::now();
        self.cx.capture_screenshot(self.window)?;
        Ok(DrawTimes {
            layout: laid_out - started,
            gpu: laid_out.elapsed(),
        })
    }

    pub fn picture(&mut self) -> Result<(u32, u32, Vec<u8>)> {
        self.draw()?;
        let image = self.cx.capture_screenshot(self.window)?;
        Ok((image.width(), image.height(), image.into_raw()))
    }
}
