use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::usage::{UsageLogSumParams, UsageLogSumResult};

use crate::daemon::Daemon;
use crate::params::field;
use crate::timestamp;

pub fn sum(daemon: &Daemon, params: Option<&Value>) -> Result<UsageLogSumResult, RpcError> {
    let params = UsageLogSumParams {
        since: field(params, "since")?,
    };
    let since = timestamp::parse(&params.since).ok_or_else(|| RpcError::invalid_params("since"))?;
    Ok(daemon.usage().since(since.unix_timestamp()))
}
