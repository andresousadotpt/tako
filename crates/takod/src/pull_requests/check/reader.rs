use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time::sleep;

use crate::arms::runner::ArmSpec;
use crate::arms::side_agent::{MayUseTools, SideAgent};
use crate::daemon::Daemon;

const LIMIT: Duration = Duration::from_secs(300);

#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    Answered(String),
    Failed(String),
    Stopped,
}

pub async fn ask(
    daemon: &Arc<Daemon>,
    spec: ArmSpec,
    prompt: &str,
    stop: oneshot::Receiver<()>,
) -> Read {
    let mut agent = match SideAgent::launch(daemon, spec, MayUseTools::AsYourRulesSay).await {
        Ok(agent) => agent,
        Err(reason) => return Read::Failed(reason),
    };
    let read = tokio::select! {
        _ = stop => Read::Stopped,
        answered = agent.ask(prompt) => answered.map_or_else(Read::Failed, Read::Answered),
        () = sleep(LIMIT) => Read::Failed("the agent took too long".to_string()),
    };
    agent.stop().await;
    read
}
