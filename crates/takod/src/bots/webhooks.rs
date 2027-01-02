mod event;
mod server;
mod signature;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::Value;
use tako_platform::secrets::SecretStore;
use tako_protocol::bot::BotWebhook;
use tokio::task::AbortHandle;

use super::changed;
use super::found::Found;
use super::line::key_of_bot;
use crate::daemon::Daemon;
use crate::definitions::bot::Trigger;
use crate::settings::file_value;

const PORT_KEY: [&str; 2] = ["webhooks", "port"];
const USUAL_PORT: u16 = 47_130;
const LOWEST_PORT: u16 = 1024;

#[derive(Default)]
pub struct Webhooks(Mutex<State>);

#[derive(Default)]
struct State {
    receivers: HashMap<String, Receiver>,
    server: Option<Server>,
    cant_listen: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct Receiver {
    key: String,
    bot: String,
    events: Vec<String>,
}

struct Server {
    port: u16,
    task: AbortHandle,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Webhooks {
    fn receiver(&self, id: &str) -> Option<Receiver> {
        self.state().receivers.get(id).cloned()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub async fn keep_listening(daemon: &Arc<Daemon>, bots: &[Found]) {
    let receivers: HashMap<String, Receiver> = bots
        .iter()
        .filter_map(|found| receiver(daemon, found))
        .collect();
    let webhooks = &daemon.bots().webhooks;
    let wanted = match receivers.is_empty() {
        true => None,
        false => Some(port(daemon)),
    };
    webhooks.state().receivers = receivers;
    let cant_listen = match wanted {
        None => {
            webhooks.state().server = None;
            None
        }
        Some(Err(why)) => {
            webhooks.state().server = None;
            Some(why)
        }
        Some(Ok(port)) => listen(daemon, port).await.err(),
    };
    let is_news = webhooks.state().cant_listen != cant_listen;
    webhooks.state().cant_listen = cant_listen;
    if is_news {
        changed(daemon);
    }
}

async fn listen(daemon: &Arc<Daemon>, port: u16) -> Result<(), String> {
    let webhooks = &daemon.bots().webhooks;
    let listens = |state: &State| state.server.as_ref().is_some_and(|one| one.port == port);
    if listens(&webhooks.state()) {
        return Ok(());
    }
    webhooks.state().server = None;
    let task = server::start(daemon, port)
        .await
        .map_err(|error| why_it_cant_listen(port, &error))?;
    webhooks.state().server = Some(Server { port, task });
    Ok(())
}

fn why_it_cant_listen(port: u16, error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::AddrInUse => format!(
            "Port {port} is in use. Set another one in settings.yaml, in webhooks.port, and in your tunnel."
        ),
        _ => format!("tako can't listen on port {port}: {error}."),
    }
}

fn receiver(daemon: &Daemon, found: &Found) -> Option<(String, Receiver)> {
    let events = events_of(found)?;
    let key = key_of_bot(found);
    let id = daemon
        .timer()
        .webhook_id(&key)
        .inspect_err(|error| tracing::warn!(%error, "can't make the address of a webhook"))
        .ok()?;
    let receiver = Receiver {
        key,
        bot: found.id.name.clone(),
        events: events.clone(),
    };
    Some((id, receiver))
}

fn events_of(found: &Found) -> Option<&Vec<String>> {
    let bot = found.read.as_ref().ok().filter(|_| found.on)?;
    match &bot.trigger {
        Trigger::Webhook { events } => Some(events),
        _ => None,
    }
}

fn port(daemon: &Daemon) -> Result<u16, String> {
    let wrong =
        || format!("webhooks.port in settings.yaml must be a number from {LOWEST_PORT} to 65535.");
    match file_value(&daemon.settings().values, &PORT_KEY.map(str::to_string)) {
        Value::Null => Ok(USUAL_PORT),
        port => port
            .as_u64()
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port >= LOWEST_PORT)
            .ok_or_else(wrong),
    }
}

fn secret_name(id: &str) -> String {
    format!("bot-webhook-{id}")
}

fn secret_of(store: &dyn SecretStore, id: &str) -> Option<String> {
    store.value(&secret_name(id)).ok()
}

pub fn forget_secret(daemon: &Daemon, key: &str) {
    let Some(id) = daemon.timer().known_webhook_id(key) else {
        return;
    };
    let secrets = &daemon.config().secrets;
    let name = secret_name(&id);
    if !secrets.contains(&name).unwrap_or(false) {
        return;
    }
    if let Err(error) = secrets.delete(&name) {
        tracing::warn!(%error, "can't delete the secret of a deleted bot's webhook");
    }
}

pub fn shown(daemon: &Daemon, found: &Found) -> Option<BotWebhook> {
    events_of(found)?;
    let key = key_of_bot(found);
    let id = daemon.timer().webhook_id(&key).ok()?;
    let reached = daemon.timer().webhook_was_reached(&key);
    let port = port(daemon).unwrap_or(USUAL_PORT);
    let secret = secret_name(&id);
    Some(BotWebhook {
        url: server::url(port, &id),
        has_secret: daemon.config().secrets.contains(&secret).unwrap_or(false),
        secret,
        cant_listen: daemon.bots().webhooks.state().cant_listen.clone(),
        reached: reached.map(|reached| reached.to_string()),
    })
}
