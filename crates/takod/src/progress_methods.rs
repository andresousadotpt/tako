use std::sync::Arc;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::RpcError;
use tako_protocol::progress::ProgressMonthResult;

use crate::daemon::Daemon;
use crate::error::without_code;
use crate::progress;

pub async fn month(daemon: Arc<Daemon>) -> Result<ProgressMonthResult, RpcError> {
    let counted = tokio::task::spawn_blocking(move || {
        let home = &daemon.config().home;
        progress::month(
            home,
            daemon.learner(),
            Timestamp::now(),
            &TimeZone::system(),
        )
    });
    counted
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?
        .map_err(|error| RpcError::internal(without_code(&error)))
}
