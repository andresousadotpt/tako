use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Clone, Default)]
pub struct Sending(Arc<Mutex<Progress>>);

#[derive(Clone, Copy, Default, PartialEq)]
enum Progress {
    #[default]
    Waits,
    Sent,
    Dropped,
}

impl Sending {
    pub fn send_unless_dropped<T>(&self, send: impl FnOnce() -> T) -> Option<T> {
        let mut progress = self.progress();
        if *progress == Progress::Dropped {
            return None;
        }
        let sent = send();
        *progress = Progress::Sent;
        Some(sent)
    }

    pub fn drop_unless_sent(&self) -> bool {
        let mut progress = self.progress();
        if *progress == Progress::Waits {
            *progress = Progress::Dropped;
        }
        *progress == Progress::Dropped
    }

    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_dropped_prompt_never_goes_out() {
        let sending = Sending::default();
        assert!(sending.drop_unless_sent());
        assert_eq!(sending.send_unless_dropped(|| "sent"), None);
        assert!(sending.drop_unless_sent());
    }

    #[test]
    fn a_sent_prompt_cant_be_dropped() {
        let sending = Sending::default();
        assert_eq!(sending.send_unless_dropped(|| "sent"), Some("sent"));
        assert!(!sending.drop_unless_sent());
    }

    #[test]
    fn a_cancel_waits_until_the_prompt_is_out() {
        let sending = Sending::default();
        let (events, order) = mpsc::channel();
        let (is_sending, started) = mpsc::channel();
        let (task_sending, task_events) = (sending.clone(), events.clone());
        let task = thread::spawn(move || {
            task_sending.send_unless_dropped(|| {
                is_sending.send(()).unwrap();
                thread::sleep(Duration::from_millis(100));
                task_events.send("prompt").unwrap();
            })
        });
        started.recv().unwrap();
        assert!(!sending.drop_unless_sent());
        events.send("cancel").unwrap();
        task.join().unwrap();
        drop(events);
        assert_eq!(order.iter().collect::<Vec<_>>(), ["prompt", "cancel"]);
    }
}
