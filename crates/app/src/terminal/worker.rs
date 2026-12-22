use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use tako_terminal::{
    Input, Modes, Modifiers, MouseAction, MouseButton, MouseEvent, Scroll, TerminalCore,
};

use super::inbox::{Inbox, Work};
use super::live::{Command, Event, Shared};

const PAUSE_WHILE_UNREAD: Duration = Duration::from_millis(4);
const LONGEST_DRAWING: Duration = Duration::from_secs(1);
const LINES_PER_WHEEL_STEP: isize = 3;

pub(super) struct Worker<Core> {
    core: Core,
    inbox: Arc<Inbox>,
    shared: Arc<Shared>,
    keys: Option<Sender<Vec<u8>>>,
    modes: Modes,
    is_at_end: bool,
    wheel_lines: isize,
    is_unpublished: bool,
    published_at: Instant,
    drawing_since: Option<Instant>,
}

impl<Core: TerminalCore> Worker<Core> {
    pub(super) fn new(
        core: Core,
        inbox: Arc<Inbox>,
        shared: Arc<Shared>,
        keys: Sender<Vec<u8>>,
    ) -> Worker<Core> {
        Worker {
            core,
            inbox,
            shared,
            keys: Some(keys),
            modes: Modes::default(),
            is_at_end: true,
            wheel_lines: 0,
            is_unpublished: false,
            published_at: Instant::now(),
            drawing_since: None,
        }
    }

    pub(super) fn run(mut self) {
        self.publish();
        loop {
            match self.inbox.next(self.publish_at()) {
                Work::Closed => return,
                Work::Command(command) => self.follow(command),
                Work::Output(output) => self.feed(&output),
                Work::OutputEnded => {
                    self.keys = None;
                    self.publish();
                    self.shared.tell(Event::OutputEnded);
                }
                Work::WaitedEnough => {}
            }
            if self
                .publish_at()
                .is_some_and(|allowed| allowed <= Instant::now())
            {
                self.publish();
            }
        }
    }

    fn feed(&mut self, output: &[u8]) {
        drop(self.core.feed(output));
        self.is_unpublished = true;
        self.drawing_since = self
            .core
            .is_mid_drawing()
            .then(|| self.drawing_since.unwrap_or_else(Instant::now));
    }

    fn publish_at(&self) -> Option<Instant> {
        if !self.is_unpublished {
            return None;
        }
        let after_the_last = if self.shared.is_unread() {
            self.published_at + PAUSE_WHILE_UNREAD
        } else {
            self.published_at
        };
        let after_the_drawing = self
            .drawing_since
            .map_or(after_the_last, |since| since + LONGEST_DRAWING);
        Some(after_the_last.max(after_the_drawing))
    }

    fn publish(&mut self) {
        let core = &mut self.core;
        let (modes, is_at_end) = self.shared.change_screen(|screen| {
            core.read_changed_rows(screen);
            (screen.modes, screen.is_at_end())
        });
        self.modes = modes;
        self.is_at_end = is_at_end;
        self.is_unpublished = false;
        self.published_at = Instant::now();
    }

    fn follow(&mut self, command: Command) {
        match command {
            Command::Key(press) => self.type_in(Input::Key(press)),
            Command::Paste { text, confirmed } => self.paste(text, confirmed),
            Command::Focus(focused) => self.send(Input::Focus(focused)),
            Command::Scroll(by) => self.scroll(by),
            Command::Wheel(lines) => self.turn_wheel(lines),
            Command::Resize(size) => {
                drop(self.core.resize(size));
                self.is_unpublished = true;
            }
            Command::SetColors(colors) => {
                drop(self.core.set_colors(&colors));
                self.is_unpublished = true;
            }
        }
    }

    fn type_in(&mut self, input: Input) {
        if self.keys.is_none() {
            return;
        }
        if !self.is_at_end {
            self.scroll(Scroll::Bottom);
        }
        self.send(input);
    }

    fn paste(&mut self, text: String, confirmed: bool) {
        if self.keys.is_none() {
            return;
        }
        let asked = text.clone();
        match self.core.encode(Input::Paste { text, confirmed }) {
            Ok(bytes) => {
                self.scroll(Scroll::Bottom);
                self.write(bytes);
            }
            Err(_) => self.shared.tell(Event::PasteNeedsAnswer(asked)),
        }
    }

    fn send(&mut self, input: Input) {
        if let Ok(bytes) = self.core.encode(input) {
            self.write(bytes);
        }
    }

    fn write(&self, bytes: Vec<u8>) {
        if let Some(keys) = &self.keys
            && !bytes.is_empty()
        {
            let _ = keys.send(bytes);
        }
    }

    fn scroll(&mut self, by: Scroll) {
        self.core.scroll(by);
        self.is_unpublished = true;
    }

    fn turn_wheel(&mut self, lines: isize) {
        if self.modes.takes_mouse {
            return;
        }
        if !self.modes.full_screen {
            return self.scroll(Scroll::Lines(lines));
        }
        self.wheel_lines += lines;
        let steps = self.wheel_lines / LINES_PER_WHEEL_STEP;
        self.wheel_lines -= steps * LINES_PER_WHEEL_STEP;
        let button = if steps < 0 {
            MouseButton::WheelUp
        } else {
            MouseButton::WheelDown
        };
        for _ in 0..steps.unsigned_abs() {
            self.send(Input::Mouse(MouseEvent {
                action: MouseAction::Press(button),
                x: 0.,
                y: 0.,
                modifiers: Modifiers::default(),
            }));
        }
    }
}
