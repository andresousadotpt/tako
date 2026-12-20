use std::sync::Arc;

use agent_client_protocol::v1::schema::{
    CreateElicitationResponse, ElicitationAction, ElicitationMode,
};
use tako_protocol::method;
use tako_protocol::types::SessionId;

use super::found;
use super::list;
use super::sign_in::{self, Asking, Owner};
use super::yours;
use crate::acp::client::SignInRequest;
use crate::daemon::Daemon;

pub struct Asker<'a> {
    pub owner: Owner,
    pub agent: &'a str,
    pub session: Option<&'a SessionId>,
}

pub async fn ask(daemon: &Daemon, asker: Asker<'_>, asked: SignInRequest) {
    let SignInRequest { request, responder } = asked;
    let ElicitationMode::Url(mode) = request.mode else {
        let _ = responder.respond(CreateElicitationResponse::new(ElicitationAction::Decline));
        return;
    };
    let names = server_names(daemon, asker.agent, asker.session).await;
    let asking = Asking {
        owner: asker.owner,
        agent: asker.agent.to_string(),
        server: sign_in::server_in(&request.message, &names),
        elicitation: mode.elicitation_id.0.to_string(),
        url: mode.url,
    };
    let reply = Box::new(move |action| {
        let _ = responder.respond(CreateElicitationResponse::new(action));
    });
    let asked = daemon.mcp().sign_ins().ask(asking, reply);
    daemon.notify_apps(method::MCP_SERVER_SIGN_IN_ASKED, asked);
    yours::notify_changed(daemon).await;
}

pub async fn complete(daemon: &Daemon, owner: &Owner, elicitation: &str) {
    let Some(signed_in) = daemon.mcp().sign_ins().complete(owner, elicitation) else {
        return;
    };
    daemon.notify_apps(method::MCP_SERVER_SIGNED_IN, signed_in);
    yours::notify_changed(daemon).await;
}

pub fn cancel(daemon: &Arc<Daemon>, owner: &Owner) {
    if !daemon.mcp().sign_ins().cancel_owner(owner) {
        return;
    }
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move { yours::notify_changed(&daemon).await });
}

async fn server_names(daemon: &Daemon, agent: &str, session: Option<&SessionId>) -> Vec<String> {
    let sources = yours::sources(daemon, session);
    let configs = daemon
        .agents()
        .profile(agent)
        .map(|profile| profile.mcp_config)
        .unwrap_or_default();
    let user_home = daemon.config().agent_env.user_home.clone();
    let agent = agent.to_string();
    tokio::task::spawn_blocking(move || {
        let yours = list::read_all(&sources)
            .servers
            .into_iter()
            .map(|server| server.name);
        let found = found::read(&agent, &configs, user_home.as_deref())
            .into_iter()
            .map(|entry| entry.name);
        yours.chain(found).collect()
    })
    .await
    .unwrap_or_default()
}
