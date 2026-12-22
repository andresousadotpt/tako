mod channel;
mod ending;
mod inbox;
mod owner;
mod queue;
pub mod shell;
mod start;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tako_platform::pty::Pty;
use tako_protocol::terminal::{Terminal, TerminalColors};
use tako_protocol::types::{RunningTerminal, SessionId, TerminalId};
use tako_terminal::clean_name;
use tokio::sync::watch;
use tokio::task::JoinSet;

pub use channel::Connected;
pub use inbox::{Attach, Command};
pub use owner::{Change, Listener};
use start::Handle;
pub use start::{Opened, open};

pub const MAX_TERMINALS: usize = 50;

struct Entry {
    session: SessionId,
    folder: PathBuf,
    handle: Handle,
    is_closing: bool,
}

#[derive(Default)]
struct State {
    last_number: u64,
    opening: usize,
    entries: BTreeMap<u64, Entry>,
    colors: Option<TerminalColors>,
    is_stopping: bool,
}

pub struct Terminals {
    state: Mutex<State>,
    held: watch::Sender<usize>,
}

impl Default for Terminals {
    fn default() -> Terminals {
        Terminals {
            state: Mutex::default(),
            held: watch::Sender::new(0),
        }
    }
}

pub struct Place<'a> {
    terminals: &'a Terminals,
    number: u64,
}

impl Place<'_> {
    pub fn terminal(&self) -> TerminalId {
        id(self.number)
    }

    pub fn take(
        self,
        session: SessionId,
        folder: PathBuf,
        opened: Opened,
        listener: Listener,
    ) -> Terminal {
        let entry = Entry {
            session,
            folder,
            handle: opened.handle,
            is_closing: false,
        };
        let shown = terminal(self.number, &entry);
        let mut state = self.terminals.state();
        state.entries.insert(self.number, entry);
        self.terminals.held.send_replace(state.entries.len());
        let _ = opened.start.send(listener);
        shown
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.terminals.state().opening -= 1;
    }
}

impl Terminals {
    pub fn reserve(&self) -> Option<Place<'_>> {
        let mut state = self.state();
        if state.opening + state.entries.len() >= MAX_TERMINALS {
            return None;
        }
        state.opening += 1;
        state.last_number += 1;
        Some(Place {
            terminals: self,
            number: state.last_number,
        })
    }

    pub fn is_stopping(&self) -> bool {
        self.state().is_stopping
    }

    pub fn colors(&self) -> Option<TerminalColors> {
        self.state().colors
    }

    pub fn set_colors(&self, colors: TerminalColors) {
        let mut state = self.state();
        state.colors = Some(colors);
        for entry in state.entries.values() {
            entry.handle.inbox.send(Command::SetColors(colors));
        }
    }

    pub fn list(&self, session: &SessionId) -> Vec<Terminal> {
        self.state()
            .entries
            .iter()
            .filter(|(_, entry)| !entry.is_closing && entry.session == *session)
            .map(|(number, entry)| terminal(*number, entry))
            .collect()
    }

    pub fn running_in(&self, session: &SessionId) -> Vec<Terminal> {
        let mut terminals = self.list(session);
        terminals.retain(|terminal| terminal.exit.is_none());
        terminals
    }

    pub fn running(&self) -> Vec<RunningTerminal> {
        self.state()
            .entries
            .iter()
            .filter(|(_, entry)| !entry.is_closing)
            .filter_map(|(number, entry)| {
                let shown = entry.handle.shown();
                shown.exit.is_none().then(|| RunningTerminal {
                    terminal: id(*number),
                    session: entry.session.clone(),
                    folder: Some(entry.folder.clone()),
                    title: shown.title,
                })
            })
            .collect()
    }

    pub fn session_of(&self, terminal: &TerminalId) -> Option<SessionId> {
        self.with(terminal, |entry| entry.session.clone())
    }

    pub fn send(&self, terminal: &TerminalId, command: Command) -> bool {
        self.with(terminal, |entry| entry.handle.inbox.send(command))
            .is_some()
    }

    pub fn close(&self, terminal: &TerminalId) -> Option<SessionId> {
        self.with(terminal, |entry| {
            entry.is_closing = true;
            entry.session.clone()
        })
    }

    pub fn close_every_one_of(&self, session: &SessionId) -> Vec<TerminalId> {
        self.close_where(|entry| entry.session == *session)
    }

    pub async fn end(&self, terminals: &[TerminalId]) {
        let mut ending = JoinSet::new();
        for terminal in terminals {
            if let Some(pty) = self.pty(terminal) {
                ending.spawn_blocking(move || ending::end_shell(&pty));
            }
        }
        ending.join_all().await;
        let mut state = self.state();
        for number in terminals.iter().filter_map(number) {
            if let Some(entry) = state.entries.remove(&number) {
                entry.handle.inbox.close();
            }
        }
        self.held.send_replace(state.entries.len());
    }

    pub async fn end_all(&self) {
        self.state().is_stopping = true;
        let terminals = self.close_where(|_| true);
        self.end(&terminals).await;
        let _ = self.held.subscribe().wait_for(|held| *held == 0).await;
    }

    fn close_where(&self, is_chosen: impl Fn(&Entry) -> bool) -> Vec<TerminalId> {
        self.state()
            .entries
            .iter_mut()
            .filter(|(_, entry)| !entry.is_closing && is_chosen(entry))
            .map(|(number, entry)| {
                entry.is_closing = true;
                id(*number)
            })
            .collect()
    }

    fn pty(&self, terminal: &TerminalId) -> Option<Arc<Pty>> {
        let number = number(terminal)?;
        let state = self.state();
        Some(Arc::clone(&state.entries.get(&number)?.handle.pty))
    }

    fn with<T>(&self, terminal: &TerminalId, act: impl FnOnce(&mut Entry) -> T) -> Option<T> {
        let number = number(terminal)?;
        let mut state = self.state();
        let entry = state.entries.get_mut(&number)?;
        (!entry.is_closing).then(|| act(entry))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn id(number: u64) -> TerminalId {
    TerminalId(number.to_string())
}

fn number(terminal: &TerminalId) -> Option<u64> {
    terminal.0.parse().ok()
}

fn program_in_front(entry: &Entry) -> Option<String> {
    let name = entry.handle.pty.program_in_front()?;
    Some(clean_name(&name)).filter(|name| !name.trim().is_empty())
}

fn terminal(number: u64, entry: &Entry) -> Terminal {
    let shown = entry.handle.shown();
    let program = match shown.exit {
        Some(_) => None,
        None => program_in_front(entry),
    };
    Terminal {
        terminal: id(number),
        session: entry.session.clone(),
        folder: entry.folder.clone(),
        arm: None,
        title: shown.title,
        program,
        exit: shown.exit,
    }
}
