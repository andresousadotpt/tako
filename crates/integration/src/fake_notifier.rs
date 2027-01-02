use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;
use tako_platform::only_holder;
use tako_protocol::home;
use tako_protocol::notifier::{
    NotificationClearParams, NotificationKey, NotificationPostParams, NotificationPostResult,
};
use tako_protocol::types::ClientKind;
use tako_protocol::{Client, Outcome, method};
use takod::Config;
use takod::app_check::AppRule;
use takod::notifications::{NotifierTimes, OpenNotifier};

use crate::WAIT;

const POLL: Duration = Duration::from_millis(10);
const QUIET: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    Posts,
    SaysNo,
    Crashes,
}

#[derive(Debug)]
pub struct FakeNotifier {
    socket: OnceLock<PathBuf>,
    does: Mutex<VecDeque<Does>>,
    opened: AtomicUsize,
    posted: Mutex<Vec<NotificationPostParams>>,
    cleared: Mutex<Vec<NotificationKey>>,
}

#[derive(Debug)]
struct Opens(Arc<FakeNotifier>);

impl OpenNotifier for Opens {
    fn is_there(&self) -> bool {
        true
    }

    fn open(&self) -> io::Result<()> {
        self.0.opened.fetch_add(1, Ordering::Relaxed);
        let notifier = Arc::clone(&self.0);
        thread::spawn(move || notifier.run());
        Ok(())
    }
}

impl FakeNotifier {
    pub fn that(does: &[Does]) -> Arc<FakeNotifier> {
        Arc::new(FakeNotifier {
            socket: OnceLock::new(),
            does: Mutex::new(does.iter().copied().collect()),
            opened: AtomicUsize::new(0),
            posted: Mutex::default(),
            cleared: Mutex::default(),
        })
    }

    pub fn put_in(self: &Arc<FakeNotifier>, config: &mut Config) {
        self.socket.get_or_init(|| home::socket_path(&config.home));
        config.notifier = Arc::new(Opens(Arc::clone(self)));
        config.notifier_rule = AppRule::ThisProcess;
        config.notifier_times = NotifierTimes {
            connects_within: WAIT,
            rests_after_a_failure: Duration::ZERO,
        };
    }

    pub fn starts_by_itself(self: &Arc<FakeNotifier>, socket: PathBuf) {
        self.socket.get_or_init(|| socket);
        let notifier = Arc::clone(self);
        thread::spawn(move || notifier.run());
    }

    pub fn times_opened(&self) -> usize {
        self.opened.load(Ordering::Relaxed)
    }

    pub fn next(&self) -> NotificationPostParams {
        wait_for("notification", || lock(&self.posted).pop())
    }

    pub fn until_cleared(&self, key: &NotificationKey) {
        wait_for("cleared notification", || {
            lock(&self.cleared).contains(key).then_some(())
        });
    }

    pub fn stays_quiet(&self) {
        thread::sleep(QUIET);
        let posted = lock(&self.posted);
        assert!(posted.is_empty(), "{posted:?}");
    }

    fn run(&self) {
        let socket = self
            .socket
            .get()
            .expect("put the notifier in a config first");
        let Ok(client) = only_holder::connect(socket) else {
            return;
        };
        let does = lock(&self.does).pop_front().unwrap_or(Does::Posts);
        let listens =
            client.hello(ClientKind::Notifier).is_ok() && client.listen_for_notifications().is_ok();
        while listens && self.takes_one(&client, does) {}
    }

    fn takes_one(&self, client: &Client, does: Does) -> bool {
        while let Ok(news) = client.notifications().try_recv() {
            if news.method == method::NOTIFICATION_CLEAR {
                let params = news.params.unwrap_or_default();
                let cleared: NotificationClearParams = serde_json::from_value(params).unwrap();
                lock(&self.cleared).extend(cleared.keys);
            }
        }
        let request = match client.requests().recv_timeout(POLL) {
            Ok(request) => request,
            Err(error) => return error == std::sync::mpsc::RecvTimeoutError::Timeout,
        };
        assert_eq!(request.method, method::NOTIFICATION_POST);
        if does == Does::Crashes {
            return false;
        }
        let allowed = does == Does::Posts;
        if allowed {
            let post = serde_json::from_value(request.params.unwrap_or_default()).unwrap();
            lock(&self.posted).push(post);
        }
        let answer = json!(NotificationPostResult { allowed });
        client.respond(request.id, Outcome::Success(answer)).is_ok()
    }
}

fn wait_for<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(started.elapsed() < WAIT, "no {what} in time");
        thread::sleep(POLL);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
