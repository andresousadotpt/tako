use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tako_protocol::RpcError;
use tako_protocol::agent::{Agent, AgentListResult};
use tako_protocol::method;
use tokio::task::JoinHandle;

use crate::agents::env::AgentEnv;
use crate::agents::installed;
use crate::agents::{Agents, Snapshot};
use crate::daemon::Daemon;
use crate::trust_methods;

const WAITS_FOR_THE_FIRST_READ: Duration = Duration::from_secs(3);
const WAITS_IN_A_CALL: Duration = Duration::from_secs(5);

pub fn start(daemon: &Arc<Daemon>) {
    installed::make_folder(daemon.agents().home());
    installed::remove_unfinished(daemon.agents().home());
    daemon.agents().reload();
    read_your_path_in_the_background(daemon);
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        tokio::time::sleep(WAITS_FOR_THE_FIRST_READ).await;
        let until_then = AgentEnv::without_your_shell(&daemon.config().agent_env);
        daemon.agents().use_until_the_first_read(until_then);
    });
}

pub async fn read_your_path_again(daemon: &Arc<Daemon>) -> AgentEnv {
    let setup = daemon.config().agent_env.clone();
    let read = daemon.agents().read_your_path(setup).await;
    if read.has_changed {
        for snapshot in daemon.agents().snapshots() {
            tokio::spawn(announce_by_name(Arc::clone(daemon), snapshot.name));
        }
    }
    read.env
}

fn read_your_path_in_the_background(daemon: &Arc<Daemon>) -> JoinHandle<AgentEnv> {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move { read_your_path_again(&daemon).await })
}

pub async fn read_your_path_in_a_call(daemon: &Arc<Daemon>) -> AgentEnv {
    let reading = read_your_path_in_the_background(daemon);
    match tokio::time::timeout(WAITS_IN_A_CALL, reading).await {
        Ok(Ok(env)) => env,
        Ok(Err(_)) | Err(_) => daemon.agents().env().await,
    }
}

async fn announce_by_name(daemon: Arc<Daemon>, name: String) {
    announce(&daemon, &name).await;
}

pub fn reload(daemon: &Arc<Daemon>) {
    let changed = daemon.agents().reload();
    if changed.is_empty() {
        return;
    }
    trust_methods::check_known(daemon);
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        for name in changed {
            announce(&daemon, &name).await;
        }
    });
}

pub async fn list(daemon: Arc<Daemon>) -> Result<AgentListResult, RpcError> {
    let env = daemon.agents().env().await;
    if env.lacks_your_shells_path {
        read_your_path_in_the_background(&daemon);
    }
    let snapshots = daemon.agents().snapshots();
    let agents =
        tokio::task::spawn_blocking(move || describe_all(daemon.agents(), &snapshots, &env))
            .await
            .map_err(|error| RpcError::internal(error.to_string()))?;
    Ok(AgentListResult { agents })
}

pub fn describe_all(agents: &Agents, snapshots: &[Snapshot], env: &AgentEnv) -> Vec<Agent> {
    thread::scope(|scope| {
        let handles: Vec<_> = snapshots
            .iter()
            .map(|snapshot| scope.spawn(move || agents.describe(snapshot, env)))
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .collect()
    })
}

pub async fn announce(daemon: &Arc<Daemon>, name: &str) {
    if let Some(agent) = describe(daemon, name).await {
        daemon.notify_apps(method::AGENT_CHANGED, agent);
    }
}

pub async fn describe(daemon: &Arc<Daemon>, name: &str) -> Option<Agent> {
    let snapshot = daemon.agents().snapshot(name)?;
    let env = daemon.agents().env().await;
    let describer = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || describer.agents().describe(&snapshot, &env))
        .await
        .ok()
}
