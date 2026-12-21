use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

pub const CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Open,
    Finishing,
    Closed,
}

#[derive(Default)]
struct State {
    chunks: VecDeque<Vec<u8>>,
    bytes: usize,
    phase: Phase,
}

pub struct ByteQueue {
    state: Mutex<State>,
    changed: Condvar,
    limit: usize,
}

impl ByteQueue {
    pub fn new(limit: usize) -> ByteQueue {
        ByteQueue {
            state: Mutex::default(),
            changed: Condvar::new(),
            limit,
        }
    }

    pub fn is_full(&self) -> bool {
        self.lacks_room(&self.state(), CHUNK_BYTES)
    }

    pub fn add(&self, bytes: &[u8]) -> bool {
        self.add_to(&mut self.state(), bytes)
    }

    pub fn add_if_room(&self, bytes: &[u8]) -> bool {
        let mut state = self.state();
        !self.lacks_room(&state, bytes.len()) && self.add_to(&mut state, bytes)
    }

    pub fn add_when_room(&self, bytes: &[u8], is_cancelled: &AtomicBool) -> bool {
        let mut state = self
            .changed
            .wait_while(self.state(), |state| {
                state.phase == Phase::Open
                    && !is_cancelled.load(Ordering::Acquire)
                    && self.lacks_room(state, bytes.len())
            })
            .unwrap_or_else(PoisonError::into_inner);
        !is_cancelled.load(Ordering::Acquire) && self.add_to(&mut state, bytes)
    }

    pub fn take(&self) -> Option<Vec<u8>> {
        let mut state = self
            .changed
            .wait_while(self.state(), |state| {
                state.phase == Phase::Open && state.chunks.is_empty()
            })
            .unwrap_or_else(PoisonError::into_inner);
        let chunk = state.chunks.pop_front()?;
        state.bytes -= chunk.len();
        self.changed.notify_all();
        Some(chunk)
    }

    pub fn finish(&self) {
        let mut state = self.state();
        if state.phase == Phase::Open {
            state.phase = Phase::Finishing;
        }
        self.changed.notify_all();
    }

    pub fn close(&self) {
        *self.state() = State {
            phase: Phase::Closed,
            ..State::default()
        };
        self.changed.notify_all();
    }

    pub fn wake(&self) {
        drop(self.state());
        self.changed.notify_all();
    }

    fn add_to(&self, state: &mut State, bytes: &[u8]) -> bool {
        if state.phase != Phase::Open {
            return false;
        }
        if bytes.is_empty() {
            return true;
        }
        state.bytes += bytes.len();
        match state.chunks.back_mut() {
            Some(last) if last.len() + bytes.len() <= CHUNK_BYTES => last.extend_from_slice(bytes),
            _ => state.chunks.push_back(bytes.to_vec()),
        }
        self.changed.notify_all();
        true
    }

    fn lacks_room(&self, state: &State, bytes: usize) -> bool {
        !state.chunks.is_empty() && state.bytes + bytes > self.limit
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use super::*;

    #[test]
    fn small_chunks_join_and_keep_their_order() {
        let queue = ByteQueue::new(CHUNK_BYTES * 4);
        assert!(queue.add(b"one ") && queue.add(b"two"));
        assert!(queue.add(&vec![b'x'; CHUNK_BYTES]));
        assert_eq!(queue.take().unwrap(), b"one two");
        assert_eq!(queue.take().unwrap().len(), CHUNK_BYTES);
    }

    #[test]
    fn a_full_queue_holds_no_more_than_its_limit() {
        let queue = ByteQueue::new(CHUNK_BYTES * 4);
        let mut held = 0;
        while !queue.is_full() {
            queue.add(&vec![0; CHUNK_BYTES]);
            held += CHUNK_BYTES;
        }
        assert_eq!(held, CHUNK_BYTES * 4);
        assert!(!queue.add_if_room(b"answer"));
        queue.take();
        assert!(!queue.is_full() && queue.add_if_room(b"answer"));
    }

    #[test]
    fn a_finished_queue_gives_what_it_holds_and_a_closed_one_nothing() {
        let queue = ByteQueue::new(CHUNK_BYTES);
        queue.add(b"last");
        queue.finish();
        assert!(!queue.add(b"late"));
        assert_eq!(queue.take().unwrap(), b"last");
        assert_eq!(queue.take(), None);

        let queue = ByteQueue::new(CHUNK_BYTES);
        queue.add(b"lost");
        queue.close();
        assert_eq!(queue.take(), None);
    }

    #[test]
    fn waiting_for_room_ends_when_cancelled() {
        let queue = Arc::new(ByteQueue::new(4));
        let is_cancelled = Arc::new(AtomicBool::new(false));
        queue.add(b"full");
        let waiting = {
            let (queue, is_cancelled) = (Arc::clone(&queue), Arc::clone(&is_cancelled));
            thread::spawn(move || queue.add_when_room(b"more", &is_cancelled))
        };
        thread::sleep(Duration::from_millis(50));
        assert!(!waiting.is_finished());
        is_cancelled.store(true, Ordering::Release);
        queue.wake();
        assert!(!waiting.join().unwrap());
        assert_eq!(queue.take().unwrap(), b"full");
    }
}
