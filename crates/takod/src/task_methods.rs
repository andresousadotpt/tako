use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::task::{
    PlanChange, TaskChangePlanParams, TaskCloseCompareParams, TaskGoOnParams, TaskStartParams,
};
use tako_protocol::types::Empty;

use crate::daemon::Daemon;
use crate::loops::for_task::ForThisTask;
use crate::loops::{before_go, runner};
use crate::params::field;
use crate::tasks;

pub async fn change_plan(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = TaskChangePlanParams {
        session: field(params.as_ref(), "session")?,
        task: field(params.as_ref(), "task")?,
        change: field(params.as_ref(), "change")?,
    };
    let (session, task) = (&params.session, &params.task);
    match params.change {
        PlanChange::Loop { name } => {
            before_go::change_loop(&daemon, session, task, &name).await?;
        }
        PlanChange::Intent { intent } => {
            before_go::change_intent(&daemon, session, task, intent).await?;
        }
        PlanChange::Known { known } => {
            let change = |own: &mut ForThisTask| own.you_know_it(known);
            before_go::change_task(&daemon, session, task, change).await?;
        }
        PlanChange::Stakes { stakes } => {
            let change = |own: &mut ForThisTask| own.you_set_the_stakes(stakes);
            before_go::change_task(&daemon, session, task, change).await?;
        }
        PlanChange::AddArm { stage, arm_file } => {
            let spot = before_go::spot(&daemon, session, task, &stage, arm_file)?;
            before_go::change_task(&daemon, session, task, |own| own.add(spot)).await?;
        }
        PlanChange::LeaveOutArm { stage, arm_file } => {
            let spot = before_go::spot(&daemon, session, task, &stage, arm_file)?;
            before_go::change_task(&daemon, session, task, |own| own.leave_out(spot)).await?;
        }
        PlanChange::ArmModel {
            stage,
            arm_file,
            model,
        } => {
            let spot = before_go::spot(&daemon, session, task, &stage, arm_file)?;
            before_go::change_task(&daemon, session, task, |own| own.set_model(spot, model))
                .await?;
        }
        PlanChange::TryAgain => before_go::try_again(&daemon, session, task).await?,
        steps => before_go::change_steps(&daemon, session, task, steps).await?,
    }
    Ok(Empty {})
}

pub async fn start(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = TaskStartParams {
        session: field(params.as_ref(), "session")?,
        task: field(params.as_ref(), "task")?,
        revision: field(params.as_ref(), "revision")?,
    };
    let starts_the_loop = runner::waits_for_go(&daemon, &params.session, &params.task);
    if starts_the_loop {
        before_go::refuse_if_every_arm_is_off(&daemon, &params.session).await?;
    }
    tasks::approve_plan(&daemon, &params.session, &params.task, params.revision)?;
    if starts_the_loop {
        runner::go_on(&daemon, &params.session, &params.task, None).await?;
    }
    Ok(Empty {})
}

pub async fn go_on(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = TaskGoOnParams {
        session: field(params.as_ref(), "session")?,
        task: field(params.as_ref(), "task")?,
        words: field(params.as_ref(), "words")?,
    };
    if runner::waits_for_go(&daemon, &params.session, &params.task) {
        return Err(RpcError::invalid_request("Press Go on the plan first."));
    }
    let words = params.words.as_deref();
    runner::go_on(&daemon, &params.session, &params.task, words).await?;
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
