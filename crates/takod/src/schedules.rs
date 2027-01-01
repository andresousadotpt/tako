pub mod found;
pub mod log;
mod output;
pub mod run;
pub mod watch;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jiff::Timestamp;
use tako_protocol::method;
use tako_protocol::schedule::ScheduleId;
use tako_protocol::types::Empty;
use tokio::sync::Notify;

use self::log::RunLog;
use self::run::Live;
use crate::daemon::Daemon;
use crate::timer::Timer;

pub struct Schedules {
    timer: Mutex<Timer>,
    live: Mutex<HashMap<ScheduleId, Live>>,
    log: RunLog,
    look_now: Arc<Notify>,
}

impl Schedules {
    pub fn new(home: &Path, started: Timestamp) -> Schedules {
        Schedules {
            timer: Mutex::new(Timer::load(home, started)),
            live: Mutex::default(),
            log: RunLog::new(home),
            look_now: Arc::default(),
        }
    }

    pub fn log(&self) -> &RunLog {
        &self.log
    }

    pub fn timer(&self) -> MutexGuard<'_, Timer> {
        self.timer.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn live(&self) -> MutexGuard<'_, HashMap<ScheduleId, Live>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn changed(daemon: &Daemon) {
    daemon.schedules().look_now.notify_one();
    tell_apps(daemon);
}

fn tell_apps(daemon: &Daemon) {
    daemon.notify_apps(method::SCHEDULE_CHANGED, Empty {});
}
