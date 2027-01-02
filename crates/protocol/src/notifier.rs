use serde::{Deserialize, Serialize};

use crate::bot::BotId;
use crate::client::{CallError, Client};
use crate::method;
use crate::schedule::ScheduleId;
use crate::types::{Empty, SessionId};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum About {
    Bot(BotId),
    Schedule(ScheduleId),
    Session(SessionId),
    Practice,
}

impl About {
    pub fn key(&self) -> NotificationKey {
        NotificationKey(serde_json::to_string(self).unwrap_or_default())
    }

    pub fn kind(&self) -> NotificationKind {
        match self {
            About::Bot(_) => NotificationKind::Bot,
            About::Schedule(_) => NotificationKind::Schedule,
            About::Session(_) => NotificationKind::Session,
            About::Practice => NotificationKind::Practice,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NotificationKey(pub String);

impl NotificationKey {
    pub fn about(&self) -> Option<About> {
        serde_json::from_str(&self.0).ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationKind {
    Bot,
    Schedule,
    Session,
    Practice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationLevel {
    Active,
    TimeSensitive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationButton {
    AskAnAgent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationPostParams {
    pub key: NotificationKey,
    pub kind: NotificationKind,
    pub title: String,
    pub text: String,
    pub level: NotificationLevel,
    pub sound: bool,
    pub button: Option<NotificationButton>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationPostResult {
    pub allowed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationClearParams {
    pub keys: Vec<NotificationKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationClickedParams {
    pub key: NotificationKey,
    pub button: Option<NotificationButton>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanPost {
    #[default]
    NotAsked,
    Yes,
    No,
    NoNotifier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationCanPostResult {
    pub can_post: CanPost,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppShowParams {
    pub about: About,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button: Option<NotificationButton>,
}

impl From<About> for AppShowParams {
    fn from(about: About) -> AppShowParams {
        AppShowParams {
            about,
            button: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInFrontParams {
    pub in_front: bool,
}

impl Client {
    pub fn listen_for_notifications(&self) -> Result<Empty, CallError> {
        self.call_as_app(method::NOTIFICATION_LISTEN, &Empty {})
    }

    pub fn say_it_was_clicked(
        &self,
        clicked: &NotificationClickedParams,
    ) -> Result<Empty, CallError> {
        self.call_as_app(method::NOTIFICATION_CLICKED, clicked)
    }

    pub fn can_post_notifications(&self) -> Result<NotificationCanPostResult, CallError> {
        self.call(method::NOTIFICATION_CAN_POST, None)
    }

    pub fn say_if_in_front(&self, params: &AppInFrontParams) -> Result<Empty, CallError> {
        self.call_with(method::APP_IN_FRONT, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::RepoId;

    #[test]
    fn a_key_says_what_its_notification_is_about() {
        let bot = |repo: Option<&str>| {
            About::Bot(BotId {
                repo: repo.map(|repo| RepoId(repo.to_string())),
                name: "fix-ci".to_string(),
            })
        };
        let about = [
            bot(None),
            bot(Some("github.com/acme/api")),
            About::Session(SessionId("1".to_string())),
            About::Practice,
        ];
        for one in &about {
            assert_eq!(one.key().about().as_ref(), Some(one));
        }
        assert_ne!(about[0].key(), about[1].key());
        assert_eq!(NotificationKey("fix-ci".to_string()).about(), None);
    }
}
