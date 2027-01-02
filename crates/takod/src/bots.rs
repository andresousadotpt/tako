pub mod confine;
pub mod fallback;
pub mod found;
pub mod heartbeat;
pub mod line;
pub mod memory;
pub mod paths;
pub mod record;
pub mod report;
pub mod run;
pub mod sandbox;
pub mod scripts;
pub mod servers;
pub mod setup;
pub mod watch;
pub mod webhooks;
pub mod wrap;

use std::collections::HashMap;
use std::mem;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jiff::civil::Date;
use tako_platform::sandbox::SandboxState;
use tako_protocol::bot::BotId;
use tako_protocol::method;
use tako_protocol::types::{Empty, SessionId};
use tokio::sync::{Notify, OnceCell};

use self::heartbeat::Heartbeats;
use self::memory::Memory;
use self::watch::{WatchedFile, WatchedValue};
use self::webhooks::Webhooks;
use crate::daemon::Daemon;
use crate::notifications::Event;
use crate::timer::key_of;

#[derive(Default)]
pub struct Bots {
    live: Mutex<HashMap<SessionId, Live>>,
    stretches: AtomicU64,
    checked_sandbox: OnceCell<SandboxState>,
    memory: Mutex<()>,
    look_now: Arc<Notify>,
    pub heartbeats: Heartbeats,
    pub webhooks: Webhooks,
}

struct Live {
    stretch: u64,
    used_a_tool: bool,
    its_loop_works: bool,
    watched: Option<Watched>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    run: SessionId,
    number: u64,
}

pub struct Watched {
    files: Vec<WatchedFile>,
    before: Vec<WatchedValue>,
}

impl Bots {
    pub fn begins(&self, run: &SessionId) -> Stretch {
        let number = self.stretches.fetch_add(1, Ordering::Relaxed);
        let live = Live {
            stretch: number,
            used_a_tool: false,
            its_loop_works: false,
            watched: None,
        };
        self.live().insert(run.clone(), live);
        Stretch {
            run: run.clone(),
            number,
        }
    }

    fn watch_from_now(&self, run: &SessionId, files: Vec<WatchedFile>) {
        let mut live = self.live();
        let Some(live) = live.get_mut(run).filter(|live| live.watched.is_none()) else {
            return;
        };
        live.watched = Some(Watched {
            before: watch::read(&files),
            files,
        });
    }

    fn is_live(&self, run: &SessionId) -> bool {
        self.live().contains_key(run)
    }

    fn now(&self, run: &SessionId) -> Option<Stretch> {
        self.live().get(run).map(|live| Stretch {
            run: run.clone(),
            number: live.stretch,
        })
    }

    fn uses_a_tool(&self, run: &SessionId) {
        if let Some(live) = self.live().get_mut(run) {
            live.used_a_tool = true;
        }
    }

    fn take_used_a_tool(&self, run: &SessionId) -> bool {
        let mut live = self.live();
        live.get_mut(run)
            .is_some_and(|live| mem::take(&mut live.used_a_tool))
    }

    fn starts_its_loop(&self, run: &SessionId) -> bool {
        let mut live = self.live();
        live.get_mut(run)
            .is_some_and(|live| !mem::replace(&mut live.its_loop_works, true))
    }

    pub fn its_loop_works(&self, run: &SessionId) -> bool {
        self.live().get(run).is_some_and(|live| live.its_loop_works)
    }

    fn ends_its_loop(&self, run: &SessionId) -> bool {
        let mut live = self.live();
        live.get_mut(run)
            .is_some_and(|live| mem::take(&mut live.its_loop_works))
    }

    fn ends(&self, stretch: &Stretch) -> Option<Option<Watched>> {
        let mut live = self.live();
        let is_this_one = live.get(&stretch.run)?.stretch == stretch.number;
        let ended = is_this_one.then(|| live.remove(&stretch.run))??;
        Some(ended.watched)
    }

    pub fn changes_memory(&self) -> MutexGuard<'_, ()> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn uses_fact(&self, memory: &Memory, name: &str, today: Date) {
        let _one_at_a_time = self.changes_memory();
        if let Err(error) = memory.use_fact(name, today) {
            tracing::warn!(%error, "can't save when a bot used a fact");
        }
    }

    fn live(&self) -> MutexGuard<'_, HashMap<SessionId, Live>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn pause(daemon: &Daemon, bot: &BotId, why: &str) {
    let key = key_of(bot.repo.as_ref(), &bot.name);
    daemon.timer().pause(&key, why.to_string());
    daemon.notifications().tell(Event::bot_is_paused(bot, why));
}

pub fn changed(daemon: &Daemon) {
    daemon.bots().look_now.notify_one();
    daemon.notify_apps(method::BOT_CHANGED, Empty {});
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_end_of_an_old_stretch_ends_nothing() {
        let bots = Bots::default();
        let run = SessionId("fix-ci-2026-12-31-0900".to_string());
        let first = bots.begins(&run);
        assert!(bots.ends(&first).is_some());
        let second = bots.begins(&run);
        assert!(bots.ends(&first).is_none());
        assert_eq!(bots.now(&run), Some(second.clone()));
        assert!(bots.ends(&second).is_some());
        assert!(!bots.is_live(&run));
    }

    #[test]
    fn a_run_has_one_loop_at_a_time_and_its_end_counts_once() {
        let bots = Bots::default();
        let run = SessionId("fix-ci-2026-12-31-0900".to_string());
        assert!(!bots.starts_its_loop(&run));
        bots.begins(&run);
        assert!(bots.starts_its_loop(&run));
        assert!(!bots.starts_its_loop(&run));
        assert!(bots.its_loop_works(&run));
        assert!(bots.ends_its_loop(&run));
        assert!(!bots.ends_its_loop(&run));
        assert!(bots.starts_its_loop(&run));
    }

    #[test]
    fn a_used_tool_counts_for_one_turn() {
        let bots = Bots::default();
        let run = SessionId("fix-ci-2026-12-31-0900".to_string());
        bots.begins(&run);
        bots.uses_a_tool(&run);
        assert!(bots.take_used_a_tool(&run));
        assert!(!bots.take_used_a_tool(&run));
    }
}
