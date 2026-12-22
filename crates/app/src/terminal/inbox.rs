use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::live::Command;

const OUTPUT_CHUNKS: usize = 2;

pub(super) enum Work {
    Command(Command),
    Output(Vec<u8>),
    OutputEnded,
    WaitedEnough,
    Closed,
}

#[derive(Default)]
struct State {
    commands: VecDeque<Command>,
    output: VecDeque<Vec<u8>>,
    output_ended: bool,
    is_closed: bool,
}

#[derive(Default)]
pub(super) struct Inbox {
    state: Mutex<State>,
    changed: Condvar,
}

impl Inbox {
    pub(super) fn send(&self, command: Command) {
        self.state().commands.push_back(command);
        self.changed.notify_all();
    }

    pub(super) fn push_output(&self, output: Vec<u8>) -> bool {
        let mut state = self
            .changed
            .wait_while(self.state(), |state| {
                !state.is_closed && state.output.len() >= OUTPUT_CHUNKS
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.is_closed {
            return false;
        }
        state.output.push_back(output);
        self.changed.notify_all();
        true
    }

    pub(super) fn end_output(&self) {
        self.state().output_ended = true;
        self.changed.notify_all();
    }

    pub(super) fn close(&self) {
        self.state().is_closed = true;
        self.changed.notify_all();
    }

    pub(super) fn next(&self, wait_until: Option<Instant>) -> Work {
        let mut state = self.state();
        loop {
            if let Some(work) = state.take() {
                self.changed.notify_all();
                return work;
            }
            state = match wait_until {
                None => self
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner),
                Some(until) => {
                    let left = until.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Work::WaitedEnough;
                    }
                    self.changed
                        .wait_timeout(state, left)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
            };
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn take(&mut self) -> Option<Work> {
        if self.is_closed {
            return Some(Work::Closed);
        }
        if let Some(command) = self.commands.pop_front() {
            return Some(Work::Command(command));
        }
        if let Some(output) = self.output.pop_front() {
            return Some(Work::Output(output));
        }
        std::mem::take(&mut self.output_ended).then_some(Work::OutputEnded)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use tako_terminal::Scroll;

    use super::*;

    #[test]
    fn a_command_goes_before_output_that_came_first() {
        let inbox = Inbox::default();
        inbox.push_output(b"log".to_vec());
        inbox.send(Command::Scroll(Scroll::Top));
        assert!(matches!(inbox.next(None), Work::Command(_)));
        assert!(matches!(inbox.next(None), Work::Output(_)));
    }

    #[test]
    fn the_end_comes_once_after_all_the_output() {
        let inbox = Inbox::default();
        inbox.push_output(b"last words".to_vec());
        inbox.end_output();
        assert!(matches!(inbox.next(None), Work::Output(_)));
        assert!(matches!(inbox.next(None), Work::OutputEnded));
        let soon = Some(Instant::now() + Duration::from_millis(1));
        assert!(matches!(inbox.next(soon), Work::WaitedEnough));
    }

    #[test]
    fn a_full_inbox_makes_the_reader_wait_until_it_closes() {
        let inbox = Arc::new(Inbox::default());
        for _ in 0..OUTPUT_CHUNKS {
            assert!(inbox.push_output(vec![0]));
        }
        let reader = thread::spawn({
            let inbox = Arc::clone(&inbox);
            move || inbox.push_output(vec![0])
        });
        inbox.close();
        assert!(!reader.join().unwrap());
        assert!(matches!(inbox.next(None), Work::Closed));
    }
}
