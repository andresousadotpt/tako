use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use tako_protocol::terminal::{GridSize, TerminalColors, TerminalExit};

use super::channel::Connected;
use super::queue::CHUNK_BYTES;

const MAX_CHUNKS: usize = 2;

pub struct Attach {
    pub request: u64,
    pub size: GridSize,
    pub connected: Connected,
}

pub enum Command {
    Attach(Attach),
    Resize(GridSize),
    SetColors(TerminalColors),
    Clear,
}

pub enum Event {
    Command(Command),
    Output(Vec<u8>),
    Ended(TerminalExit),
    TimeIsUp,
    Closed,
}

#[derive(Default)]
struct State {
    commands: VecDeque<Command>,
    chunks: VecDeque<Vec<u8>>,
    exit: Option<TerminalExit>,
    closed: bool,
}

#[derive(Default)]
pub struct Inbox {
    state: Mutex<State>,
    changed: Condvar,
}

impl Inbox {
    pub fn send(&self, command: Command) {
        self.state().commands.push_back(command);
        self.changed.notify_all();
    }

    pub fn add_output(&self, output: &[u8]) -> bool {
        let mut state = self
            .changed
            .wait_while(self.state(), |state| {
                !state.closed && !has_room(state, output.len())
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.closed {
            return false;
        }
        match state.chunks.back_mut() {
            Some(last) if last.len() + output.len() <= CHUNK_BYTES => {
                last.extend_from_slice(output);
            }
            _ => state.chunks.push_back(output.to_vec()),
        }
        self.changed.notify_all();
        true
    }

    pub fn end(&self, exit: TerminalExit) {
        self.state().exit = Some(exit);
        self.changed.notify_all();
    }

    pub fn close(&self) {
        self.state().closed = true;
        self.changed.notify_all();
    }

    pub fn wake(&self) {
        drop(self.state());
        self.changed.notify_all();
    }

    pub fn next(&self, until: Option<Instant>, takes_output: impl Fn() -> bool) -> Event {
        let mut state = self.state();
        loop {
            if let Some(event) = take_event(&mut state, &takes_output) {
                self.changed.notify_all();
                return event;
            }
            let now = Instant::now();
            state = match until {
                Some(until) if until <= now => return Event::TimeIsUp,
                Some(until) => {
                    self.changed
                        .wait_timeout(state, until - now)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner),
            };
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn has_room(state: &State, bytes: usize) -> bool {
    state.chunks.len() < MAX_CHUNKS
        || state
            .chunks
            .back()
            .is_some_and(|last| last.len() + bytes <= CHUNK_BYTES)
}

fn take_event(state: &mut State, takes_output: &impl Fn() -> bool) -> Option<Event> {
    if state.closed {
        return Some(Event::Closed);
    }
    if let Some(command) = state.commands.pop_front() {
        return Some(Event::Command(command));
    }
    if !state.chunks.is_empty() && !takes_output() {
        return None;
    }
    if let Some(chunk) = state.chunks.pop_front() {
        return Some(Event::Output(chunk));
    }
    state.exit.take().map(Event::Ended)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_command_comes_before_output_and_the_end_comes_last() {
        let inbox = Inbox::default();
        inbox.add_output(b"a");
        inbox.end(TerminalExit::Code(0));
        inbox.send(Command::Clear);
        assert!(matches!(
            inbox.next(None, || true),
            Event::Command(Command::Clear)
        ));
        assert!(matches!(inbox.next(None, || true), Event::Output(chunk) if chunk == b"a"));
        assert!(matches!(
            inbox.next(None, || true),
            Event::Ended(TerminalExit::Code(0))
        ));
        let soon = Instant::now() + Duration::from_millis(1);
        assert!(matches!(inbox.next(Some(soon), || true), Event::TimeIsUp));
    }

    #[test]
    fn output_waits_when_the_inbox_is_full_and_stops_when_it_closes() {
        let inbox = Arc::new(Inbox::default());
        let reader = {
            let inbox = Arc::clone(&inbox);
            thread::spawn(move || {
                (0..100)
                    .take_while(|_| inbox.add_output(&[0; CHUNK_BYTES]))
                    .count()
            })
        };
        thread::sleep(Duration::from_millis(50));
        assert_eq!(inbox.state().chunks.len(), MAX_CHUNKS);
        assert!(matches!(inbox.next(None, || true), Event::Output(_)));
        thread::sleep(Duration::from_millis(50));
        inbox.close();
        assert_eq!(reader.join().unwrap(), MAX_CHUNKS + 1);
        assert!(matches!(inbox.next(None, || true), Event::Closed));
    }

    #[test]
    fn output_stays_in_the_inbox_until_the_owner_takes_it() {
        let inbox = Inbox::default();
        inbox.add_output(b"one ");
        inbox.add_output(b"two");
        inbox.end(TerminalExit::Code(0));
        let soon = Instant::now() + Duration::from_millis(1);
        assert!(matches!(inbox.next(Some(soon), || false), Event::TimeIsUp));
        inbox.send(Command::Clear);
        assert!(matches!(
            inbox.next(None, || false),
            Event::Command(Command::Clear)
        ));
        assert!(matches!(inbox.next(None, || true), Event::Output(chunk) if chunk == b"one two"));
        assert!(matches!(inbox.next(None, || false), Event::Ended(_)));
    }
}
