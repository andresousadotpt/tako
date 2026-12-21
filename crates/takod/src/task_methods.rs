use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::task::{TaskChangePlanParams, TaskCloseCompareParams, TaskStartParams};
use tako_protocol::types::Empty;

use crate::daemon::Daemon;
use crate::params::field;
use crate::tasks;

pub fn change_plan(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = TaskChangePlanParams {
        session: field(params, "session")?,
        task: field(params, "task")?,
        change: field(params, "change")?,
    };
    tasks::change_plan(daemon, &params.session, &params.task, params.change)?;
    Ok(Empty {})
}

pub fn start(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = TaskStartParams {
        session: field(params, "session")?,
        task: field(params, "task")?,
        revision: field(params, "revision")?,
    };
    tasks::approve_plan(daemon, &params.session, &params.task, params.revision)?;
    Ok(Empty {})
}

pub fn close_compare(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = TaskCloseCompareParams {
        session: field(params, "session")?,
        task: field(params, "task")?,
        compare: field(params, "compare")?,
    };
    tasks::close_compare(daemon, &params.session, &params.task, &params.compare)?;
    Ok(Empty {})
}
