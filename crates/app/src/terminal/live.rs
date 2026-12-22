use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use tako_protocol::terminal::{GridSize, TerminalChannel, TerminalColors};
use tako_terminal::{
    Cell, GhosttyCore, KeyPress, Link, Modifiers, MouseEvent, Screen, Scroll, SelectStep,
    TerminalCore,
};

use super::inbox::Inbox;
use super::worker::Worker;

const READ_BYTES: usize = 64 * 1024;

pub type Output = Box<dyn Read + Send>;

pub struct Channel {
    snapshot_bytes: u64,
    output: Output,
    socket: UnixStream,
}

impl Channel {
    pub fn new(snapshot_bytes: u64, output: Output, socket: UnixStream) -> Channel {
        Channel {
            snapshot_bytes,
            output,
            socket,
        }
    }
}

impl TryFrom<TerminalChannel> for Channel {
    type Error = io::Error;

    fn try_from(channel: TerminalChannel) -> io::Result<Channel> {
        let snapshot_bytes = channel.snapshot_bytes();
        let (output, socket) = channel.split()?;
        Ok(Channel::new(snapshot_bytes, Box::new(output), socket))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Key(KeyPress),
    Text(String),
    Paste { text: String, confirmed: bool },
    Focus(bool),
    Scroll(Scroll),
    Mouse(MouseEvent),
    Wheel(Wheel),
    Select(SelectStep),
    FindLink(LinkQuestion),
    Resize(GridSize),
    SetColors(TerminalColors),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wheel {
    pub lines: isize,
    pub x: f32,
    pub y: f32,
    pub modifiers: Modifiers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkQuestion {
    pub cell: Cell,
    pub asked_by: AskedBy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskedBy {
    ThePointer,
    NewOutput,
    AClick,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Changed,
    PasteNeedsAnswer(String),
    SelectedText(String),
    LinkFound(LinkQuestion, Option<Link>),
    ProgramCopied,
    OutputEnded,
    CantRestore,
}

pub(super) struct Shared {
    screen: Mutex<Screen>,
    is_unread: AtomicBool,
    copied: Mutex<Option<String>>,
    events: UnboundedSender<Event>,
}

impl Shared {
    pub(super) fn keep_copied(&self, text: String) {
        let before = self.copied().replace(text);
        if before.is_none() {
            self.tell(Event::ProgramCopied);
        }
    }

    fn copied(&self) -> MutexGuard<'_, Option<String>> {
        self.copied.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn change_screen<R>(&self, change: impl FnOnce(&mut Screen) -> R) -> R {
        let changed = change(&mut self.screen());
        if !self.is_unread.swap(true, Ordering::SeqCst) {
            self.tell(Event::Changed);
        }
        changed
    }

    pub(super) fn is_unread(&self) -> bool {
        self.is_unread.load(Ordering::SeqCst)
    }

    pub(super) fn tell(&self, event: Event) {
        let _ = self.events.unbounded_send(event);
    }

    fn read_screen<R>(&self, read: impl FnOnce(&Screen) -> R) -> R {
        self.is_unread.store(false, Ordering::SeqCst);
        read(&self.screen())
    }

    fn screen(&self) -> MutexGuard<'_, Screen> {
        self.screen.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct LiveTerminal {
    inbox: Arc<Inbox>,
    shared: Arc<Shared>,
    socket: UnixStream,
}

impl LiveTerminal {
    pub fn start(
        channel: Channel,
        colors: TerminalColors,
    ) -> io::Result<(LiveTerminal, UnboundedReceiver<Event>)> {
        let (events, receiver) = unbounded();
        let inbox = Arc::new(Inbox::default());
        let shared = Arc::new(Shared {
            screen: Mutex::default(),
            is_unread: AtomicBool::new(false),
            copied: Mutex::default(),
            events,
        });
        let socket = channel.socket.try_clone()?;
        let running = Running {
            inbox: Arc::clone(&inbox),
            shared: Arc::clone(&shared),
        };
        named_thread("terminal", move || running.run(channel, colors))?;
        let live = LiveTerminal {
            inbox,
            shared,
            socket,
        };
        Ok((live, receiver))
    }

    pub fn send(&self, command: Command) {
        self.inbox.send(command);
    }

    pub fn read_screen<R>(&self, read: impl FnOnce(&Screen) -> R) -> R {
        self.shared.read_screen(read)
    }

    pub fn take_copied(&self) -> Option<String> {
        self.shared.copied().take()
    }
}

impl Drop for LiveTerminal {
    fn drop(&mut self) {
        self.inbox.close();
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

struct Running {
    inbox: Arc<Inbox>,
    shared: Arc<Shared>,
}

impl Running {
    fn run(self, channel: Channel, colors: TerminalColors) {
        let Channel {
            snapshot_bytes,
            mut output,
            socket,
        } = channel;
        let Some(mut core) = self.restore(output.as_mut(), snapshot_bytes) else {
            return self.shared.tell(Event::CantRestore);
        };
        core.set_colors(&colors);
        let keys = match start_threads(output, socket, &self.inbox) {
            Ok(keys) => keys,
            Err(error) => {
                tracing::warn!(%error, "can't start the threads of a terminal");
                return self.shared.tell(Event::CantRestore);
            }
        };
        Worker::new(core, self.inbox, self.shared, keys).run();
    }

    fn restore(&self, output: &mut dyn Read, snapshot_bytes: u64) -> Option<GhosttyCore> {
        let mut snapshot = output.take(snapshot_bytes);
        let core = GhosttyCore::restore(&mut snapshot, &mut |ready| {
            self.shared.change_screen(|screen| *screen = ready);
        });
        let rest = io::copy(&mut snapshot, &mut io::sink());
        core.ok().filter(|_| rest.is_ok())
    }
}

fn start_threads(
    output: Output,
    socket: UnixStream,
    inbox: &Arc<Inbox>,
) -> io::Result<mpsc::Sender<Vec<u8>>> {
    let (keys, typed) = mpsc::channel();
    named_thread("terminal-keys", move || write_keys(socket, &typed))?;
    let inbox = Arc::clone(inbox);
    named_thread("terminal-output", move || read_output(output, &inbox))?;
    Ok(keys)
}

fn named_thread(name: &str, run: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new().name(name.to_string()).spawn(run)?;
    Ok(())
}

fn write_keys(mut socket: UnixStream, typed: &mpsc::Receiver<Vec<u8>>) {
    while let Ok(bytes) = typed.recv() {
        if socket.write_all(&bytes).is_err() {
            return;
        }
    }
}

fn read_output(mut output: Output, inbox: &Inbox) {
    let mut buffer = vec![0; READ_BYTES];
    loop {
        match output.read(&mut buffer) {
            Ok(0) => break,
            Ok(length) => {
                if !inbox.push_output(buffer[..length].to_vec()) {
                    return;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    inbox.end_output();
}
