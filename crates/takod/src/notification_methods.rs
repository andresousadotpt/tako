use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::notifier::{
    AppShowParams, NotificationButton, NotificationCanPostResult, NotificationKey,
};
use tako_protocol::types::Empty;

use crate::clients::ConnectionId;
use crate::daemon::Daemon;
use crate::params::field;

pub fn listen(daemon: &Daemon, notifier: ConnectionId) -> Empty {
    daemon.notifications().notifier_listens(notifier);
    Empty {}
}

pub fn clicked(daemon: &Arc<Daemon>, params: Option<&Value>) -> Result<Empty, RpcError> {
    let key: NotificationKey = field(params, "key")?;
    let button: Option<NotificationButton> = field(params, "button")?;
    let about = key.about().ok_or_else(|| RpcError::invalid_params("key"))?;
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move { daemon.show_in_app(AppShowParams { about, button }).await });
    Ok(Empty {})
}

pub fn can_post(daemon: &Daemon) -> NotificationCanPostResult {
    NotificationCanPostResult {
        can_post: daemon.notifications().can_post(),
    }
}

pub fn in_front(
    daemon: &Daemon,
    app: ConnectionId,
    params: Option<&Value>,
) -> Result<Empty, RpcError> {
    let in_front = field(params, "in_front")?;
    daemon.notifications().app_is_in_front(app, in_front);
    Ok(Empty {})
}
