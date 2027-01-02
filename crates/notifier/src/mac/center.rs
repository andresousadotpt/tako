use std::path::Path;
use std::sync::mpsc;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSArray, NSError, NSString};
use objc2_user_notifications::{UNAuthorizationOptions, UNUserNotificationCenter};
use tako_protocol::notifier::{NotificationKey, NotificationPostParams, NotificationPostResult};

use super::request::request_of;
use crate::center::Center;

pub struct MacCenter;

impl Center for MacCenter {
    fn post(&self, post: &NotificationPostParams, takod: &Path) -> NotificationPostResult {
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let allowed = asks_once(&center);
        if allowed {
            let says_why = RcBlock::new(|error: *mut NSError| {
                if let Some(why) = what_went_wrong(error) {
                    tracing::warn!(why, "macOS didn't take a notification");
                }
            });
            let request = request_of(post, takod);
            center.addNotificationRequest_withCompletionHandler(&request, Some(&says_why));
        }
        NotificationPostResult { allowed }
    }

    fn clear(&self, keys: &[NotificationKey]) {
        let keys: Vec<_> = keys.iter().map(|key| NSString::from_str(&key.0)).collect();
        UNUserNotificationCenter::currentNotificationCenter()
            .removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(&keys));
    }
}

fn asks_once(center: &UNUserNotificationCenter) -> bool {
    let (sender, answer) = mpsc::channel();
    let hears = RcBlock::new(move |allowed: Bool, error: *mut NSError| {
        if let Some(why) = what_went_wrong(error) {
            tracing::info!(why, "macOS doesn't let tako post");
        }
        let _ = sender.send(allowed.as_bool());
    });
    let what = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound;
    center.requestAuthorizationWithOptions_completionHandler(what, &hears);
    answer.recv().unwrap_or(false)
}

fn what_went_wrong(error: *mut NSError) -> Option<String> {
    let error = unsafe { error.as_ref() }?;
    Some(error.localizedDescription().to_string())
}
