pub mod found;
pub mod log;
mod output;
pub mod run;
pub mod watch;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tako_protocol::method;
use tako_protocol::schedule::ScheduleId;
use tako_protocol::types::Empty;
use tokio::sync::Notify;

use self::log::RunLog;
use self::run::Live;
use crate::daemon::Daemon;

pub struct Schedules {
    live: Mutex<HashMap<ScheduleId, Live>>,
    log: RunLog,
    look_now: Arc<Notify>,
}

impl Schedules {
    pub fn new(home: &Path) -> Schedules {
        Schedules {
            live: Mutex::default(),
            log: RunLog::new(home),
            look_now: Arc::default(),
        }
    }

    pub fn log(&self) -> &RunLog {
        &self.log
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
