use std::io::{self, Read};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tako_platform::pty::{LoginShell, Pty};
use tako_protocol::terminal::{GridSize, TerminalColors, TerminalExit};
use tako_terminal::{CANCEL_SEQUENCE, GhosttyCore, Request, TerminalCore};

use super::inbox::{Command, Event, Inbox};

const CHUNK_BYTES: usize = 64 * 1024;
const COMPRESS_AFTER: Duration = Duration::from_secs(5);
const TITLE_PAUSE: Duration = Duration::from_millis(100);
const SEQUENCE_WAIT: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Title,
    Ended(TerminalExit),
}

pub type Listener = Box<dyn Fn(Change) + Send>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub title: String,
    pub exit: Option<TerminalExit>,
}

pub struct Handle {
    pub pty: Arc<Pty>,
    pub inbox: Arc<Inbox>,
    shown: Arc<Mutex<Shown>>,
}

impl Handle {
    pub fn shown(&self) -> Shown {
        lock(&self.shown).clone()
    }
}

pub struct Opened {
    pub handle: Handle,
    pub start: Sender<Listener>,
}

pub fn open(
    size: GridSize,
    colors: Option<TerminalColors>,
    title: String,
    shell: LoginShell,
) -> io::Result<Opened> {
    let (result_sender, result) = mpsc::channel();
    let (start, started) = mpsc::channel();
    thread::Builder::new()
        .name("terminal-owner".to_string())
        .spawn(move || own(size, colors, title, &shell, &result_sender, &started))?;
    let handle = result
        .recv()
        .map_err(|_| io::Error::other("the terminal's thread stopped"))??;
    Ok(Opened { handle, start })
}

fn own(
    size: GridSize,
    colors: Option<TerminalColors>,
    title: String,
    shell: &LoginShell,
    result: &Sender<io::Result<Handle>>,
    started: &Receiver<Listener>,
) {
    let (core, handle) = match prepare(size, colors, title, shell) {
        Ok(prepared) => prepared,
        Err(error) => {
            let _ = result.send(Err(error));
            return;
        }
    };
    let owner = Owner {
        core,
        pty: Arc::clone(&handle.pty),
        inbox: Arc::clone(&handle.inbox),
        shown: Arc::clone(&handle.shown),
        listener: Box::new(|_| {}),
        title_due: None,
        clear_by: None,
        compress_at: None,
    };
    let _ = result.send(Ok(handle));
    if let Ok(listener) = started.recv() {
        Owner { listener, ..owner }.run();
    }
}

fn prepare(
    size: GridSize,
    colors: Option<TerminalColors>,
    title: String,
    shell: &LoginShell,
) -> io::Result<(GhosttyCore, Handle)> {
    let mut core = GhosttyCore::new(size).map_err(io::Error::other)?;
    if let Some(colors) = colors {
        core.set_colors(&colors);
    }
    let pty = Arc::new(Pty::open(size, shell)?);
    let inbox = Arc::new(Inbox::default());
    if let Err(error) = start_reader(&pty, &inbox) {
        pty.kill();
        return Err(error);
    }
    let shown = Arc::new(Mutex::new(Shown { title, exit: None }));
    Ok((core, Handle { pty, inbox, shown }))
}

fn start_reader(pty: &Arc<Pty>, inbox: &Arc<Inbox>) -> io::Result<()> {
    let output = pty.file()?;
    let pty = Arc::clone(pty);
    let inbox = Arc::clone(inbox);
    thread::Builder::new()
        .name("terminal-reader".to_string())
        .spawn(move || {
            read_all(output, &inbox);
            let exit = pty.wait_for_exit().unwrap_or(TerminalExit::Code(-1));
            inbox.end(exit);
        })?;
    Ok(())
}

fn read_all(mut output: impl Read, inbox: &Inbox) {
    let mut buffer = vec![0; CHUNK_BYTES];
    loop {
        match output.read(&mut buffer) {
            Ok(length) if length > 0 => {
                if !inbox.add_output(buffer[..length].to_vec()) {
                    return;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Ok(_) | Err(_) => return,
        }
    }
}

struct Owner {
    core: GhosttyCore,
    pty: Arc<Pty>,
    inbox: Arc<Inbox>,
    shown: Arc<Mutex<Shown>>,
    listener: Listener,
    title_due: Option<Instant>,
    clear_by: Option<Instant>,
    compress_at: Option<Instant>,
}

impl Owner {
    fn run(mut self) {
        loop {
            match self.inbox.next(self.next_deadline()) {
                Event::Command(command) => self.obey(command),
                Event::Output(chunk) => self.feed(&chunk),
                Event::Ended(exit) => self.ended(exit),
                Event::TimeIsUp => {}
                Event::Closed => return,
            }
            self.do_what_is_due(Instant::now());
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        [self.title_due, self.clear_by, self.compress_at]
            .into_iter()
            .flatten()
            .min()
    }

    fn do_what_is_due(&mut self, now: Instant) {
        if self.title_due.is_some_and(|due| due <= now) {
            self.title_due = None;
            (self.listener)(Change::Title);
        }
        if self.clear_by.is_some_and(|by| by <= now) {
            self.feed(CANCEL_SEQUENCE);
            self.clear_by = None;
        }
        if self.compress_at.is_some_and(|at| at <= now) {
            self.compress_at = None;
            self.core.compress();
        }
    }

    fn obey(&mut self, command: Command) {
        let requests = match command {
            Command::Resize(size) => {
                if let Err(error) = self.pty.resize(size) {
                    tracing::debug!(%error, "can't resize a terminal");
                }
                self.core.resize(size)
            }
            Command::SetColors(colors) => self.core.set_colors(&colors),
            Command::Clear => {
                self.clear_by = Some(Instant::now() + SEQUENCE_WAIT);
                self.try_to_clear();
                Vec::new()
            }
        };
        self.answer(requests);
        self.compress_at = Some(Instant::now() + COMPRESS_AFTER);
    }

    fn feed(&mut self, output: &[u8]) {
        let requests = self.core.feed(output);
        self.answer(requests);
        self.try_to_clear();
        self.compress_at = Some(Instant::now() + COMPRESS_AFTER);
    }

    fn try_to_clear(&mut self) {
        if self.clear_by.is_some() && self.core.clear().is_some() {
            self.clear_by = None;
        }
    }

    fn answer(&mut self, requests: Vec<Request>) {
        for request in requests {
            match request {
                Request::Title(title) => self.set_title(title),
                Request::Answer(_) | Request::CopyToClipboard(_) => {}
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

    fn ended(&mut self, exit: TerminalExit) {
        lock(&self.shown).exit = Some(exit);
        (self.listener)(Change::Ended(exit));
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
