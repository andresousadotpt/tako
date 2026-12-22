use std::fs::File;
use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use tako_platform::pty::{Pty, PtyCommand};
use tako_protocol::terminal::{GridSize, TerminalColors, TerminalExit};
use tako_terminal::{GhosttyCore, TerminalCore};

use super::ending::end_every_process_of;
use super::inbox::Inbox;
use super::owner::{Listener, Owner};
use super::queue::{ByteQueue, CHUNK_BYTES};

const INPUT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub title: String,
    pub exit: Option<TerminalExit>,
}

pub struct Handle {
    pub pty: Arc<Pty>,
    pub inbox: Arc<Inbox>,
    pub shown: Arc<Mutex<Shown>>,
}

impl Handle {
    pub fn shown(&self) -> Shown {
        lock(&self.shown).clone()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leftovers {
    GoOn,
    End,
}

pub struct Start {
    pub title: String,
    pub command: PtyCommand,
    pub leftovers: Leftovers,
}

pub struct Opened {
    pub handle: Handle,
    pub listen: Sender<Listener>,
}

pub fn open(size: GridSize, colors: Option<TerminalColors>, start: Start) -> io::Result<Opened> {
    let (result_sender, result) = mpsc::channel();
    let (listen, listener) = mpsc::channel();
    thread::Builder::new()
        .name("terminal-owner".to_string())
        .spawn(move || own(size, colors, start, &result_sender, &listener))?;
    let handle = result
        .recv()
        .map_err(|_| io::Error::other("the terminal's thread stopped"))??;
    Ok(Opened { handle, listen })
}

fn own(
    size: GridSize,
    colors: Option<TerminalColors>,
    start: Start,
    result: &Sender<io::Result<Handle>>,
    listener: &Receiver<Listener>,
) {
    let (core, handle, input) = match prepare(size, colors, start) {
        Ok(prepared) => prepared,
        Err(error) => {
            let _ = result.send(Err(error));
            return;
        }
    };
    let owner = Owner::new(core, &handle, input);
    let _ = result.send(Ok(handle));
    if let Ok(listener) = listener.recv() {
        owner.run(&listener);
    }
}

fn prepare(
    size: GridSize,
    colors: Option<TerminalColors>,
    start: Start,
) -> io::Result<(GhosttyCore, Handle, Arc<ByteQueue>)> {
    let mut core = GhosttyCore::new(size).map_err(io::Error::other)?;
    if let Some(colors) = colors {
        core.set_colors(&colors);
    }
    let pty = Arc::new(Pty::open(size, &start.command)?);
    let inbox = Arc::new(Inbox::default());
    let input = Arc::new(ByteQueue::new(INPUT_BYTES));
    let started = start_reader(&pty, &inbox, start.leftovers)
        .and_then(|()| start_writer(pty.file()?, &input));
    if let Err(error) = started {
        pty.kill();
        return Err(error);
    }
    let shown = Arc::new(Mutex::new(Shown {
        title: start.title,
        exit: None,
    }));
    Ok((core, Handle { pty, inbox, shown }, input))
}

fn start_reader(pty: &Arc<Pty>, inbox: &Arc<Inbox>, leftovers: Leftovers) -> io::Result<()> {
    let output = pty.file()?;
    let pty = Arc::clone(pty);
    let inbox = Arc::clone(inbox);
    thread::Builder::new()
        .name("terminal-reader".to_string())
        .spawn(move || {
            read_all(output, &inbox);
            let exit = pty.wait_for_exit().unwrap_or(TerminalExit::Code(-1));
            if leftovers == Leftovers::End {
                end_every_process_of(pty.session());
            }
            inbox.end(exit);
        })?;
    Ok(())
}

fn start_writer(mut pty: File, input: &Arc<ByteQueue>) -> io::Result<()> {
    let input = Arc::clone(input);
    thread::Builder::new()
        .name("terminal-writer".to_string())
        .spawn(move || {
            while let Some(bytes) = input.take() {
                if pty.write_all(&bytes).is_err() {
                    break;
                }
            }
            input.close();
        })?;
    Ok(())
}

fn read_all(mut output: impl Read, inbox: &Inbox) {
    let mut buffer = vec![0; CHUNK_BYTES];
    loop {
        match output.read(&mut buffer) {
            Ok(length) if length > 0 => {
                if !inbox.add_output(&buffer[..length]) {
                    return;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Ok(_) | Err(_) => return,
        }
    }
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
