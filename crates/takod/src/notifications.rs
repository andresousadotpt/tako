mod delivery;
mod event;
mod notifier_app;
mod outbox;
mod route;

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures::FutureExt;
use tako_protocol::notifier::{About, CanPost};
use tokio::sync::{Notify, watch};
use tokio::time::timeout;

pub use self::delivery::{NotifierTimes, start};
pub use self::event::Event;
pub use self::notifier_app::{NotifierApp, OpenNotifier};
use self::outbox::Outbox;
use crate::clients::ConnectionId;

#[derive(Default)]
pub struct Notifications {
    outbox: Mutex<Outbox>,
    apps_in_front: Mutex<HashSet<ConnectionId>>,
    notifier: watch::Sender<Option<ConnectionId>>,
    can_post: Mutex<CanPost>,
    ready_to_practice: Mutex<Option<usize>>,
    has_news: Arc<Notify>,
}

impl Notifications {
    pub fn tell(&self, event: Event) {
        if lock(&self.apps_in_front).is_empty() {
            self.outbox().post(event);
            self.has_news.notify_one();
        }
    }

    pub fn clear(&self, about: &About) {
        self.outbox().clear(about.key());
        self.has_news.notify_one();
    }

    pub fn practice_items_are_ready(&self, count: usize) {
        let before = lock(&self.ready_to_practice).replace(count);
        if count == 0 {
            self.clear(&About::Practice);
        } else if before == Some(0) {
            self.tell(Event::practice_is_ready(count));
        }
    }

    pub fn app_is_in_front(&self, app: ConnectionId, in_front: bool) {
        let mut apps = lock(&self.apps_in_front);
        if in_front {
            apps.insert(app);
        } else {
            apps.remove(&app);
        }
    }

    pub fn notifier_listens(&self, notifier: ConnectionId) {
        self.has_news.notify_one();
        self.notifier.send_replace(Some(notifier));
    }

    pub fn connection_ended(&self, connection: ConnectionId) {
        self.app_is_in_front(connection, false);
        self.notifier.send_if_modified(|notifier| {
            let was_it = *notifier == Some(connection);
            notifier.take_if(|_| was_it);
            was_it
        });
    }

    pub fn can_post(&self) -> CanPost {
        *lock(&self.can_post)
    }

    fn set_can_post(&self, can_post: CanPost) {
        *lock(&self.can_post) = can_post;
    }

    fn notifier(&self) -> Option<ConnectionId> {
        *self.notifier.borrow()
    }

    async fn a_notifier_listens_within(&self, limit: Duration) -> bool {
        let mut notifier = self.notifier.subscribe();
        let listens = timeout(limit, notifier.wait_for(Option::is_some)).await;
        listens.is_ok_and(|listens| listens.is_ok())
    }

    fn hears_the_news(&self) {
        self.has_news.notified().now_or_never();
    }

    fn outbox(&self) -> MutexGuard<'_, Outbox> {
        lock(&self.outbox)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: ConnectionId = 1;

    fn waits(notifications: &Notifications) -> bool {
        notifications.outbox().next().is_some()
    }

    #[test]
    fn nothing_waits_while_tako_is_in_front() {
        let notifications = Notifications::default();
        notifications.app_is_in_front(APP, true);
        notifications.tell(Event::practice_is_ready(3));
        assert!(!waits(&notifications));
        notifications.connection_ended(APP);
        notifications.tell(Event::practice_is_ready(3));
        assert!(waits(&notifications));
    }

    #[test]
    fn practice_tells_you_only_when_it_goes_up_from_nothing() {
        let notifications = Notifications::default();
        notifications.practice_items_are_ready(3);
        assert!(!waits(&notifications));
        notifications.practice_items_are_ready(0);
        notifications.practice_items_are_ready(2);
        assert!(waits(&notifications));
        notifications.practice_items_are_ready(0);
        assert!(!waits(&notifications));
    }

    #[test]
    fn only_the_newest_notifier_listens() {
        let notifications = Notifications::default();
        notifications.notifier_listens(1);
        notifications.notifier_listens(2);
        notifications.connection_ended(1);
        assert_eq!(notifications.notifier(), Some(2));
        notifications.connection_ended(2);
        assert_eq!(notifications.notifier(), None);
    }
}
