use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use tako_protocol::terminal::{GridSize, TerminalColors, TerminalExit};

const MAX_CHUNKS: usize = 2;

#[derive(Debug)]
pub enum Command {
    Resize(GridSize),
    SetColors(TerminalColors),
    Clear,
}

#[derive(Debug)]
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

    pub fn add_output(&self, chunk: Vec<u8>) -> bool {
        let mut state = self
            .changed
            .wait_while(self.state(), |state| {
                !state.closed && state.chunks.len() >= MAX_CHUNKS
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.closed {
            return false;
        }
        state.chunks.push_back(chunk);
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

    pub fn next(&self, until: Option<Instant>) -> Event {
        let mut state = self.state();
        loop {
            if let Some(event) = take_event(&mut state) {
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

fn take_event(state: &mut State) -> Option<Event> {
    if state.closed {
        return Some(Event::Closed);
    }
    if let Some(command) = state.commands.pop_front() {
        return Some(Event::Command(command));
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
        inbox.add_output(b"a".to_vec());
        inbox.end(TerminalExit::Code(0));
        inbox.send(Command::Clear);
        assert!(matches!(inbox.next(None), Event::Command(Command::Clear)));
        assert!(matches!(inbox.next(None), Event::Output(chunk) if chunk == b"a"));
        assert!(matches!(
            inbox.next(None),
            Event::Ended(TerminalExit::Code(0))
        ));
        let soon = Instant::now() + Duration::from_millis(1);
        assert!(matches!(inbox.next(Some(soon)), Event::TimeIsUp));
    }

    #[test]
    fn output_waits_when_the_inbox_is_full_and_stops_when_it_closes() {
        let inbox = Arc::new(Inbox::default());
        let reader = {
            let inbox = Arc::clone(&inbox);
            thread::spawn(move || (0..100).take_while(|_| inbox.add_output(vec![0])).count())
        };
        thread::sleep(Duration::from_millis(50));
        assert_eq!(inbox.state().chunks.len(), MAX_CHUNKS);
        assert!(matches!(inbox.next(None), Event::Output(_)));
        thread::sleep(Duration::from_millis(50));
        inbox.close();
        assert_eq!(reader.join().unwrap(), MAX_CHUNKS + 1);
        assert!(matches!(inbox.next(None), Event::Closed));
    }
}
