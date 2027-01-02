use std::mem;
use std::sync::Arc;
use std::time::Duration;

use tako_protocol::Outcome;
use tako_protocol::home::socket_path;
use tako_protocol::method;
use tako_protocol::notifier::{
    CanPost, NotificationClearParams, NotificationPostParams, NotificationPostResult,
};
use tokio::task::spawn_blocking;
use tokio::time::{Instant, sleep_until};

use super::event::Event;
use super::route::Settings;
use crate::clients::ConnectionId;
use crate::daemon::Daemon;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotifierTimes {
    pub connects_within: Duration,
    pub rests_after_a_failure: Duration,
}

impl Default for NotifierTimes {
    fn default() -> NotifierTimes {
        NotifierTimes {
            connects_within: Duration::from_secs(10),
            rests_after_a_failure: Duration::from_secs(60),
        }
    }
}

pub fn start(daemon: &Arc<Daemon>) {
    let courier = Courier {
        daemon: Arc::clone(daemon),
        rests_until: Instant::now(),
        may_try_again: true,
    };
    tokio::spawn(courier.run());
}

struct Courier {
    daemon: Arc<Daemon>,
    rests_until: Instant,
    may_try_again: bool,
}

enum Step {
    Next,
    WaitForNews,
}

impl Courier {
    async fn run(mut self) {
        let has_news = Arc::clone(&self.daemon.notifications().has_news);
        loop {
            has_news.notified().await;
            while let Some((event, post)) = self.next() {
                if let Step::WaitForNews = self.deliver(&event, post).await {
                    break;
                }
            }
            self.send_clears();
        }
    }

    fn next(&self) -> Option<(Event, NotificationPostParams)> {
        let notifications = self.daemon.notifications();
        let all = self.daemon.settings().values;
        let settings = Settings::of(&all);
        loop {
            let event = notifications.outbox().next()?;
            if self.can_post() && settings.lets_through(&event) {
                let post = settings.post_of(&event, &self.daemon.secret_values());
                return Some((event, post));
            }
            notifications.outbox().is_done_with(&event);
        }
    }

    fn can_post(&self) -> bool {
        let notifications = self.daemon.notifications();
        match notifications.can_post() {
            CanPost::No | CanPost::NoNotifier => false,
            CanPost::Yes | CanPost::NotAsked => {
                let is_there = notifications.notifier().is_some() || self.has_a_notifier();
                if !is_there {
                    tracing::info!("this build has no notifier, so notifications stay in tako");
                    notifications.set_can_post(CanPost::NoNotifier);
                }
                is_there
            }
        }
    }

    fn has_a_notifier(&self) -> bool {
        self.daemon.config().notifier.is_there()
    }

    async fn deliver(&mut self, event: &Event, post: NotificationPostParams) -> Step {
        let Some(notifier) = self.daemon.notifications().notifier() else {
            return self.open_the_notifier().await;
        };
        self.send_clears();
        let Some(answer) = self.ask(notifier, post).await else {
            return if mem::take(&mut self.may_try_again) {
                Step::Next
            } else {
                self.rest("the notifier ended before it answered")
            };
        };
        self.may_try_again = true;
        let notifications = self.daemon.notifications();
        notifications.set_can_post(if answer.allowed {
            CanPost::Yes
        } else {
            CanPost::No
        });
        notifications.outbox().is_done_with(event);
        Step::Next
    }

    async fn open_the_notifier(&mut self) -> Step {
        sleep_until(self.rests_until).await;
        let notifier = Arc::clone(&self.daemon.config().notifier);
        let takod = socket_path(&self.daemon.config().home);
        let opened = spawn_blocking(move || notifier.open(&takod)).await;
        if let Err(error) = opened.map_err(std::io::Error::other).flatten() {
            return self.rest(&error.to_string());
        }
        let limit = self.daemon.config().notifier_times.connects_within;
        if self
            .daemon
            .notifications()
            .a_notifier_listens_within(limit)
            .await
        {
            self.daemon.notifications().hears_the_news();
            Step::Next
        } else {
            self.rest("the notifier didn't connect")
        }
    }

    fn rest(&mut self, why: &str) -> Step {
        tracing::warn!(why, "can't post a notification yet");
        self.rests_until =
            Instant::now() + self.daemon.config().notifier_times.rests_after_a_failure;
        Step::WaitForNews
    }

    async fn ask(
        &self,
        notifier: ConnectionId,
        post: NotificationPostParams,
    ) -> Option<NotificationPostResult> {
        let answer = self
            .daemon
            .ask_connection(notifier, method::NOTIFICATION_POST, post)?;
        match answer.await.ok()? {
            Outcome::Success(result) => serde_json::from_value(result).ok(),
            Outcome::Failure(_) => None,
        }
    }

    fn send_clears(&self) {
        let notifications = self.daemon.notifications();
        let Some(notifier) = notifications.notifier() else {
            return;
        };
        let keys = notifications.outbox().take_clears();
        if !keys.is_empty() {
            let params = NotificationClearParams { keys };
            self.daemon
                .notify_connections(&[notifier], method::NOTIFICATION_CLEAR, params);
        }
    }
}
