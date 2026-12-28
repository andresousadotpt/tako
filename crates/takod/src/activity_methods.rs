use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::activity::{ActivityListParams, ActivityListResult};

use crate::daemon::Daemon;
use crate::params::field;

pub fn list(daemon: &Daemon, params: Option<&Value>) -> Result<ActivityListResult, RpcError> {
    let params = ActivityListParams {
        session: field(params, "session")?,
    };
    daemon.session_file(&params.session)?;
    let rows = daemon.activity().list(&params.session);
    Ok(ActivityListResult { rows })
}
