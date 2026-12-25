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
use tako_protocol::arm::ArmId;
use tako_protocol::terminal::{MAX_TERMINALS, Terminal, TerminalColors};
use tako_protocol::types::{RunningCli, RunningTerminal, SessionId, TerminalId};
use tako_terminal::clean_name;
use tokio::sync::watch;
use tokio::task::JoinSet;

pub use channel::Connected;
pub use ending::end_every_process_of;
pub use inbox::{Attach, Command};
pub use owner::{Change, Listener};
use start::Handle;
pub use start::{Leftovers, Opened, Start, open};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub session: SessionId,
    pub folder: PathBuf,
    pub cli: Option<RunningCli>,
}

struct Entry {
    origin: Origin,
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

    pub fn take(self, origin: Origin, opened: Opened, listener: Listener) -> Terminal {
        let entry = Entry {
            origin,
            handle: opened.handle,
            is_closing: false,
        };
        let shown = terminal(self.number, &entry);
        self.terminals.state().entries.insert(self.number, entry);
        let _ = opened.listen.send(listener);
        shown
    }
}

impl State {
    fn held(&self) -> usize {
        self.opening + self.entries.len()
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut state = self.terminals.state();
        state.opening -= 1;
        self.terminals.held.send_replace(state.held());
    }
}

impl Terminals {
    pub fn reserve(&self) -> Option<Place<'_>> {
        let mut state = self.state();
        if state.held() >= MAX_TERMINALS {
            return None;
        }
        state.opening += 1;
        self.held.send_replace(state.held());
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
            .filter(|(_, entry)| !entry.is_closing && entry.origin.session == *session)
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
                    session: entry.origin.session.clone(),
                    folder: Some(entry.origin.folder.clone()),
                    repo: None,
                    cli: entry.origin.cli.clone(),
                    title: shown.title,
                    session_title: None,
                })
            })
            .collect()
    }

    pub fn session_of(&self, terminal: &TerminalId) -> Option<SessionId> {
        self.with(terminal, |entry| entry.origin.session.clone())
    }

    pub fn send(&self, terminal: &TerminalId, command: Command) -> bool {
        self.with(terminal, |entry| entry.handle.inbox.send(command))
            .is_some()
    }

    pub fn close(&self, terminal: &TerminalId) -> Option<SessionId> {
        self.with(terminal, |entry| {
            entry.is_closing = true;
            entry.origin.session.clone()
        })
    }

    pub fn close_every_one_of(&self, session: &SessionId) -> Vec<TerminalId> {
        self.close_where(|entry| entry.origin.session == *session)
    }

    pub fn close_all(&self) -> Vec<TerminalId> {
        self.state().is_stopping = true;
        self.close_where(|_| true)
    }

    pub fn arms_in(&self, terminals: &[TerminalId]) -> Vec<(ArmId, TerminalId)> {
        let state = self.state();
        terminals
            .iter()
            .filter_map(|terminal| {
                let entry = state.entries.get(&number(terminal)?)?;
                let cli = entry.origin.cli.as_ref()?;
                Some((cli.arm.clone(), terminal.clone()))
            })
            .collect()
    }

    pub async fn end(&self, terminals: &[TerminalId]) {
        let mut ending = JoinSet::new();
        for terminal in terminals {
            if let Some((pty, end)) = self.ending_of(terminal) {
                ending.spawn_blocking(move || end(&pty));
            }
        }
        ending.join_all().await;
        let mut state = self.state();
        for number in terminals.iter().filter_map(number) {
            if let Some(entry) = state.entries.remove(&number) {
                entry.handle.inbox.close();
            }
        }
        self.held.send_replace(state.held());
    }

    pub async fn until_all_have_ended(&self) {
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

    fn ending_of(&self, terminal: &TerminalId) -> Option<(Arc<Pty>, ending::EndProcesses)> {
        let number = number(terminal)?;
        let state = self.state();
        let entry = state.entries.get(&number)?;
        let end = match entry.origin.cli {
            Some(_) => ending::end_cli,
            None => ending::end_shell,
        };
        Some((Arc::clone(&entry.handle.pty), end))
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
        session: entry.origin.session.clone(),
        folder: entry.origin.folder.clone(),
        arm: entry.origin.cli.as_ref().map(|cli| cli.arm.clone()),
        title: shown.title,
        program,
        exit: shown.exit,
    }
}
