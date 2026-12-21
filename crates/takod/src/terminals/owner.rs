use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tako_platform::pty::Pty;
use tako_protocol::frame::encode_line;
use tako_protocol::terminal::{GridSize, TerminalAttachResult, TerminalExit};
use tako_protocol::{Response, RpcError};
use tako_terminal::{CANCEL_SEQUENCE, GhosttyCore, Request, SnapshotError, TerminalCore};

use super::channel::Channel;
use super::inbox::{Attach, Command, Event, Inbox};
use super::queue::ByteQueue;
use super::start::{Handle, Shown, lock};

const COMPRESS_AFTER: Duration = Duration::from_secs(5);
const TITLE_PAUSE: Duration = Duration::from_millis(100);
const SEQUENCE_WAIT: Duration = Duration::from_millis(100);
const STALL_LIMIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Title,
    Ended(TerminalExit),
}

pub type Listener = Box<dyn Fn(Change) + Send>;

pub struct Owner {
    core: GhosttyCore,
    pty: Arc<Pty>,
    inbox: Arc<Inbox>,
    input: Arc<ByteQueue>,
    shown: Arc<Mutex<Shown>>,
    channel: Option<Channel>,
    attach: Option<Attach>,
    has_ended: bool,
    title_due: Option<Instant>,
    sequence_due: Option<Instant>,
    wants_clear: bool,
    stalled_until: Option<Instant>,
    compress_at: Option<Instant>,
}

impl Owner {
    pub fn new(core: GhosttyCore, handle: &Handle, input: Arc<ByteQueue>) -> Owner {
        Owner {
            core,
            pty: Arc::clone(&handle.pty),
            inbox: Arc::clone(&handle.inbox),
            input,
            shown: Arc::clone(&handle.shown),
            channel: None,
            attach: None,
            has_ended: false,
            title_due: None,
            sequence_due: None,
            wants_clear: false,
            stalled_until: None,
            compress_at: None,
        }
    }

    pub fn run(mut self, listener: &Listener) {
        loop {
            self.note_stall();
            let event = self
                .inbox
                .next(self.next_deadline(), || !self.is_channel_full());
            match event {
                Event::Command(command) => self.obey(command),
                Event::Output(chunk) => self.feed(&chunk),
                Event::Ended(exit) => self.ended(exit, listener),
                Event::TimeIsUp => {}
                Event::Closed => return,
            }
            self.do_what_is_due(Instant::now(), listener);
        }
    }

    fn is_channel_full(&self) -> bool {
        self.channel.as_ref().is_some_and(Channel::is_full)
    }

    fn note_stall(&mut self) {
        if self.is_channel_full() {
            self.stalled_until
                .get_or_insert_with(|| Instant::now() + STALL_LIMIT);
        } else {
            self.stalled_until = None;
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        [
            self.title_due,
            self.sequence_due,
            self.stalled_until,
            self.compress_at,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn do_what_is_due(&mut self, now: Instant, listener: &Listener) {
        let is_due = |time: Option<Instant>| time.is_some_and(|time| time <= now);
        if is_due(self.title_due) {
            self.title_due = None;
            listener(Change::Title);
        }
        if is_due(self.sequence_due) {
            self.sequence_due = None;
            self.feed(CANCEL_SEQUENCE);
        }
        if is_due(self.stalled_until) && self.is_channel_full() {
            tracing::info!("closed a terminal channel that stopped reading");
            self.channel = None;
        }
        if is_due(self.compress_at) {
            self.compress_at = None;
            self.core.compress();
        }
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::Resize(size) => self.resize(size),
            Command::SetColors(colors) => {
                let requests = self.core.set_colors(&colors);
                self.answer(requests);
            }
            Command::Clear => {
                self.wants_clear = true;
                self.do_between_sequences();
            }
            Command::Attach(attach) => {
                self.channel = None;
                self.resize(attach.size);
                self.attach = Some(attach);
                self.do_between_sequences();
            }
        }
        self.compress_at = Some(Instant::now() + COMPRESS_AFTER);
    }

    fn resize(&mut self, size: GridSize) {
        if let Err(error) = self.pty.resize(size) {
            tracing::debug!(%error, "can't resize a terminal");
        }
        let requests = self.core.resize(size);
        self.answer(requests);
    }

    fn feed(&mut self, output: &[u8]) {
        self.stalled_until = None;
        self.send(output);
        let requests = self.core.feed(output);
        self.answer(requests);
        self.do_between_sequences();
        self.compress_at = Some(Instant::now() + COMPRESS_AFTER);
    }

    fn send(&self, output: &[u8]) {
        if let Some(channel) = &self.channel {
            channel.send(output);
        }
    }

    fn do_between_sequences(&mut self) {
        if self.wants_clear
            && let Some(clearing) = self.core.clear()
        {
            self.wants_clear = false;
            self.send(&clearing);
        }
        if let Some(attach) = self.attach.take() {
            self.attach = self.try_to_attach(attach);
        }
        if self.wants_clear || self.attach.is_some() {
            self.sequence_due
                .get_or_insert_with(|| Instant::now() + SEQUENCE_WAIT);
        } else {
            self.sequence_due = None;
        }
    }

    fn try_to_attach(&mut self, attach: Attach) -> Option<Attach> {
        let first = match self.core.snapshot() {
            Ok(snapshot) => {
                let snapshot_bytes = snapshot.len() as u64;
                let result = TerminalAttachResult { snapshot_bytes };
                let result = serde_json::to_value(result).unwrap_or_default();
                let mut first = line(&Response::success(attach.request, result));
                first.extend_from_slice(&snapshot);
                Ok(first)
            }
            Err(SnapshotError::UnfinishedSequence) => return Some(attach),
            Err(error @ SnapshotError::Failed) => {
                tracing::warn!(%error, "can't attach a terminal");
                let error = RpcError::internal(format!("Can't show the terminal: {error}."));
                Err(line(&Response::failure(Some(attach.request), error)))
            }
        };
        let is_over = self.has_ended || first.is_err();
        let (Ok(first) | Err(first)) = first;
        match Channel::open(attach.connected, &first, &self.input, &self.inbox) {
            Ok(channel) => {
                if is_over {
                    channel.finish();
                }
                self.channel = Some(channel);
            }
            Err(error) => tracing::warn!(%error, "can't open a terminal channel"),
        }
        None
    }

    fn answer(&mut self, requests: Vec<Request>) {
        for request in requests {
            match request {
                Request::Answer(answer) => {
                    self.input.add_if_room(&answer);
                }
                Request::Title(title) => self.set_title(title),
                Request::CopyToClipboard(_) => {}
            }
        }
    }

    fn set_title(&mut self, title: String) {
        let mut shown = lock(&self.shown);
        if title.is_empty() || shown.title == title {
            return;
        }
        shown.title = title;
        self.title_due
            .get_or_insert_with(|| Instant::now() + TITLE_PAUSE);
    }

    fn ended(&mut self, exit: TerminalExit, listener: &Listener) {
        self.has_ended = true;
        lock(&self.shown).exit = Some(exit);
        if let Some(channel) = &self.channel {
            channel.finish();
        }
        self.input.close();
        listener(Change::Ended(exit));
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.input.close();
    }
}

fn line(response: &Response) -> Vec<u8> {
    encode_line(response).unwrap_or_default()
}
