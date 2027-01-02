use std::path::Path;

use tako_protocol::notifier::{NotificationKey, NotificationPostParams, NotificationPostResult};

pub trait Center {
    fn post(&self, post: &NotificationPostParams, takod: &Path) -> NotificationPostResult;
    fn clear(&self, keys: &[NotificationKey]);
}
