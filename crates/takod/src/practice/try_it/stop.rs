use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tako_protocol::practice::ItemRef;
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

const POLL: Duration = Duration::from_millis(20);
const LONGEST_END: Duration = Duration::from_secs(20);

#[derive(Debug, Clone)]
pub struct Stop(watch::Receiver<bool>);

#[derive(Debug, Default)]
pub struct Tries(Mutex<State>);

#[derive(Debug, Default)]
struct State {
    is_over: bool,
    now: Option<Now>,
}

#[derive(Debug)]
struct Now {
    item: ItemRef,
    stop: Arc<watch::Sender<bool>>,
}

pub struct Turn<'a> {
    tries: &'a Tries,
    pub stop: Stop,
    _sender: Arc<watch::Sender<bool>>,
}

impl Stop {
    pub fn is_asked(&self) -> bool {
        *self.0.borrow()
    }

    pub async fn asked(&mut self) {
        if self.0.wait_for(|is_asked| *is_asked).await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

impl Tries {
    pub fn begin(&self, item: &ItemRef) -> Option<Turn<'_>> {
        let mut state = self.state();
        if state.is_over || state.now.is_some() {
            return None;
        }
        let (sender, stop) = watch::channel(false);
        let sender = Arc::new(sender);
        state.now = Some(Now {
            item: item.clone(),
            stop: Arc::clone(&sender),
        });
        Some(Turn {
            tries: self,
            stop: Stop(stop),
            _sender: sender,
        })
    }

    pub fn stop(&self, item: &ItemRef) {
        let state = self.state();
        if let Some(now) = state.now.as_ref().filter(|now| now.item == *item) {
            now.stop.send_replace(true);
        }
    }

    pub async fn stop_all(&self) {
        {
            let mut state = self.state();
            state.is_over = true;
            if let Some(now) = &state.now {
                now.stop.send_replace(true);
            }
        }
        let ended = async {
            while self.state().now.is_some() {
                sleep(POLL).await;
            }
        };
        if timeout(LONGEST_END, ended).await.is_err() {
            tracing::warn!("a practice test didn't end before takod stopped");
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.tries.state().now = None;
    }
}

#[cfg(test)]
impl Stop {
    pub fn never() -> Stop {
        Stop(watch::channel(false).1)
    }

    pub fn asked_already() -> Stop {
        Stop(watch::channel(true).1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str) -> ItemRef {
        ItemRef {
            repo: None,
            name: name.to_string(),
        }
    }

    #[test]
    fn one_test_runs_at_a_time() {
        let tries = Tries::default();
        let first = tries.begin(&item("one")).unwrap();
        assert!(tries.begin(&item("two")).is_none());
        tries.stop(&item("two"));
        assert!(!first.stop.is_asked());
        tries.stop(&item("one"));
        assert!(first.stop.is_asked());
        drop(first);
        assert!(!tries.begin(&item("two")).unwrap().stop.is_asked());
    }

    #[tokio::test]
    async fn nothing_starts_once_takod_stops() {
        let tries = Tries::default();
        tries.stop_all().await;
        assert!(tries.begin(&item("one")).is_none());
    }
}
