use std::path::{Path, PathBuf};

use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSDictionary, NSSet, NSString, ns_string};
use objc2_user_notifications::{
    UNMutableNotificationContent, UNNotificationAction, UNNotificationActionOptions,
    UNNotificationCategory, UNNotificationCategoryOptions, UNNotificationDefaultActionIdentifier,
    UNNotificationInterruptionLevel, UNNotificationRequest, UNNotificationSound,
};
use tako_protocol::notifier::{
    NotificationButton, NotificationClickedParams, NotificationKey, NotificationKind,
    NotificationLevel, NotificationPostParams,
};

use crate::click::Click;

const TAKOD: &str = "takod";
const ASK_AN_AGENT: &str = "ask-an-agent";
const ASK_AN_AGENT_TITLE: &str = "Ask an agent";

pub fn categories() -> Retained<NSSet<UNNotificationCategory>> {
    let ask = UNNotificationAction::actionWithIdentifier_title_options(
        &NSString::from_str(ASK_AN_AGENT),
        &NSString::from_str(ASK_AN_AGENT_TITLE),
        UNNotificationActionOptions::empty(),
    );
    let category = UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(
        &NSString::from_str(ASK_AN_AGENT),
        &NSArray::from_retained_slice(&[ask]),
        &NSArray::new(),
        UNNotificationCategoryOptions::empty(),
    );
    NSSet::from_retained_slice(&[category])
}

pub fn request_of(post: &NotificationPostParams, takod: &Path) -> Retained<UNNotificationRequest> {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&post.title));
    content.setBody(&NSString::from_str(&post.text));
    content.setThreadIdentifier(group_of(post.kind));
    content.setInterruptionLevel(match post.level {
        NotificationLevel::Active => UNNotificationInterruptionLevel::Active,
        NotificationLevel::TimeSensitive => UNNotificationInterruptionLevel::TimeSensitive,
    });
    if post.sound {
        content.setSound(Some(&UNNotificationSound::defaultSound()));
    }
    if let Some(NotificationButton::AskAnAgent) = post.button {
        content.setCategoryIdentifier(&NSString::from_str(ASK_AN_AGENT));
    }
    let takod = NSString::from_str(&takod.to_string_lossy());
    let remembers = NSDictionary::from_slices(&[&*NSString::from_str(TAKOD)], &[&*takod]);
    unsafe { content.setUserInfo(&Retained::cast_unchecked(remembers)) };
    UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&post.key.0),
        &content,
        None,
    )
}

fn group_of(kind: NotificationKind) -> &'static NSString {
    match kind {
        NotificationKind::Bot => ns_string!("bot"),
        NotificationKind::Schedule => ns_string!("schedule"),
        NotificationKind::Session => ns_string!("session"),
        NotificationKind::Practice => ns_string!("practice"),
    }
}

pub fn click_on(request: &UNNotificationRequest, action: &NSString) -> Option<Click> {
    let button = if action.to_string() == ASK_AN_AGENT {
        Some(NotificationButton::AskAnAgent)
    } else if action == unsafe { UNNotificationDefaultActionIdentifier } {
        None
    } else {
        return None;
    };
    let remembers = request.content().userInfo();
    let takod = remembers.objectForKey(&NSString::from_str(TAKOD))?;
    let takod = takod.downcast::<NSString>().ok()?;
    Some(Click {
        takod: PathBuf::from(takod.to_string()),
        clicked: NotificationClickedParams {
            key: NotificationKey(request.identifier().to_string()),
            button,
        },
    })
}

#[cfg(test)]
mod tests {
    use objc2_user_notifications::UNNotificationDismissActionIdentifier;
    use tako_protocol::notifier::About;

    use super::*;

    const SOCKET: &str = "/tmp/tako/takod.sock";

    fn post() -> NotificationPostParams {
        NotificationPostParams {
            key: About::Practice.key(),
            kind: NotificationKind::Practice,
            title: "3 practice items are ready".to_string(),
            text: "Recall first".to_string(),
            level: NotificationLevel::Active,
            sound: false,
            button: None,
        }
    }

    #[test]
    fn a_notification_shows_what_takod_says() {
        let request = request_of(&post(), Path::new(SOCKET));
        let content = request.content();
        assert_eq!(request.identifier().to_string(), post().key.0);
        assert_eq!(content.title().to_string(), post().title);
        assert_eq!(content.body().to_string(), post().text);
        assert_eq!(content.threadIdentifier().to_string(), "practice");
        assert_eq!(
            content.interruptionLevel(),
            UNNotificationInterruptionLevel::Active
        );
        assert!(content.sound().is_none());
        assert!(content.categoryIdentifier().is_empty());
    }

    #[test]
    fn what_needs_you_can_be_loud_and_have_a_button() {
        let loud = NotificationPostParams {
            level: NotificationLevel::TimeSensitive,
            sound: true,
            button: Some(NotificationButton::AskAnAgent),
            ..post()
        };
        let content = request_of(&loud, Path::new(SOCKET)).content();
        assert_eq!(
            content.interruptionLevel(),
            UNNotificationInterruptionLevel::TimeSensitive
        );
        assert!(content.sound().is_some());
        let button = categories().anyObject().unwrap();
        assert_eq!(content.categoryIdentifier(), button.identifier());
        let title = button.actions().firstObject().unwrap().title();
        assert_eq!(title.to_string(), "Ask an agent");
    }

    #[test]
    fn a_click_knows_its_notification_and_its_takod() {
        let request = request_of(&post(), Path::new(SOCKET));
        let click = |button| Click {
            takod: PathBuf::from(SOCKET),
            clicked: NotificationClickedParams {
                key: post().key,
                button,
            },
        };
        let clicked = click_on(&request, unsafe { UNNotificationDefaultActionIdentifier });
        assert_eq!(clicked, Some(click(None)));
        let pressed = click_on(&request, &NSString::from_str(ASK_AN_AGENT));
        assert_eq!(pressed, Some(click(Some(NotificationButton::AskAnAgent))));
        let dismissed = click_on(&request, unsafe { UNNotificationDismissActionIdentifier });
        assert_eq!(dismissed, None);
    }
}
