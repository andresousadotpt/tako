pub mod confine;
pub mod fallback;
pub mod found;
pub mod paths;
pub mod record;
pub mod run;
pub mod sandbox;
pub mod scripts;
pub mod servers;
pub mod watch;
pub mod wrap;

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use tako_platform::sandbox::SandboxState;
use tako_protocol::method;
use tako_protocol::types::{Empty, SessionId};
use tokio::sync::OnceCell;

use self::watch::{WatchedFile, WatchedValue};
use crate::daemon::Daemon;

#[derive(Default)]
pub struct Bots {
    live: Mutex<HashMap<SessionId, Option<Watched>>>,
    checked_sandbox: OnceCell<SandboxState>,
}

pub struct Watched {
    files: Vec<WatchedFile>,
    before: Vec<WatchedValue>,
}

impl Bots {
    pub fn begins(&self, run: &SessionId) {
        self.live().insert(run.clone(), None);
    }

    fn watch_from_now(&self, run: &SessionId, files: Vec<WatchedFile>) {
        if let Some(watched @ None) = self.live().get_mut(run) {
            *watched = Some(Watched {
                before: watch::read(&files),
                files,
            });
        }
    }

    fn is_live(&self, run: &SessionId) -> bool {
        self.live().contains_key(run)
    }

    fn ends(&self, run: &SessionId) -> Option<Option<Watched>> {
        self.live().remove(run)
    }

    fn live(&self) -> MutexGuard<'_, HashMap<SessionId, Option<Watched>>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn changed(daemon: &Daemon) {
    daemon.notify_apps(method::BOT_CHANGED, Empty {});
}
