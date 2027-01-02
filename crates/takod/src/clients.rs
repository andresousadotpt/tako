use std::collections::HashMap;

use serde_json::Value;
use tako_protocol::frame;
use tako_protocol::types::ClientKind;
use tako_protocol::{Notification, Outcome, Request, Response};
use tokio::sync::{mpsc, oneshot};

pub type ConnectionId = u64;
pub type Outbox = mpsc::UnboundedSender<Vec<u8>>;

pub fn send(outbox: &Outbox, message: &impl serde::Serialize) {
    match frame::encode_line(message) {
        Ok(line) => {
            let _ = outbox.send(line);
        }
        Err(error) => tracing::error!(%error, "can't encode a message"),
    }
}

struct Client {
    kind: ClientKind,
    protocol_matches: bool,
    outbox: Outbox,
    next_request_id: u64,
    waiting: HashMap<u64, oneshot::Sender<Outcome>>,
}

impl Client {
    fn is_app(&self) -> bool {
        self.kind == ClientKind::App
    }

    fn is_ready_app(&self) -> bool {
        self.is_app() && self.protocol_matches
    }

    fn ask(&mut self, method: &str, params: Value) -> oneshot::Receiver<Outcome> {
        self.next_request_id += 1;
        let id = self.next_request_id;
        let (sender, receiver) = oneshot::channel();
        self.waiting.insert(id, sender);
        send(&self.outbox, &Request::new(id, method, Some(params)));
        receiver
    }
}

#[derive(Default)]
pub struct Clients {
    by_connection: HashMap<ConnectionId, Client>,
}

impl Clients {
    pub fn add(
        &mut self,
        connection: ConnectionId,
        kind: ClientKind,
        protocol_matches: bool,
        outbox: Outbox,
    ) {
        let client = Client {
            kind,
            protocol_matches,
            outbox,
            next_request_id: 0,
            waiting: HashMap::new(),
        };
        self.by_connection.insert(connection, client);
    }

    pub fn remove(&mut self, connection: ConnectionId) {
        self.by_connection.remove(&connection);
    }

    pub fn clear(&mut self) {
        self.by_connection.clear();
    }

    pub fn has_ready_app(&self) -> bool {
        self.by_connection.values().any(Client::is_ready_app)
    }

    pub fn notify_apps(&self, notification: &Notification) {
        for client in self.by_connection.values().filter(|client| client.is_app()) {
            send(&client.outbox, notification);
        }
    }

    pub fn notify(&self, connections: &[ConnectionId], notification: &Notification) {
        for client in connections
            .iter()
            .filter_map(|connection| self.by_connection.get(connection))
        {
            send(&client.outbox, notification);
        }
    }

    pub fn ask_newest_app(
        &mut self,
        method: &str,
        params: Value,
    ) -> Option<oneshot::Receiver<Outcome>> {
        let newest_app = self
            .by_connection
            .iter_mut()
            .filter(|(_, client)| client.is_ready_app())
            .max_by_key(|(connection, _)| **connection)
            .map(|(_, client)| client)?;
        Some(newest_app.ask(method, params))
    }

    pub fn ask(
        &mut self,
        connection: ConnectionId,
        method: &str,
        params: Value,
    ) -> Option<oneshot::Receiver<Outcome>> {
        let client = self.by_connection.get_mut(&connection)?;
        Some(client.ask(method, params))
    }

    pub fn deliver(&mut self, connection: ConnectionId, response: Response) {
        let Some(id) = response.id else {
            return;
        };
        let waiting = self
            .by_connection
            .get_mut(&connection)
            .and_then(|client| client.waiting.remove(&id));
        if let Some(sender) = waiting {
            let _ = sender.send(response.outcome);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tako_protocol::Message;

    use super::*;

    fn outbox() -> (Outbox, mpsc::UnboundedReceiver<Vec<u8>>) {
        mpsc::unbounded_channel()
    }

    fn next_message(lines: &mut mpsc::UnboundedReceiver<Vec<u8>>) -> Option<Message> {
        let line = lines.try_recv().ok()?;
        Message::parse(line.strip_suffix(b"\n").unwrap()).ok()
    }

    #[test]
    fn notifies_only_app_clients() {
        let mut clients = Clients::default();
        let (app, mut app_lines) = outbox();
        let (cli, mut cli_lines) = outbox();
        clients.add(1, ClientKind::App, true, app);
        clients.add(2, ClientKind::Cli, true, cli);
        clients.notify_apps(&Notification::new("takod.status_changed", None));
        assert!(matches!(
            next_message(&mut app_lines),
            Some(Message::Notification(_))
        ));
        assert!(next_message(&mut cli_lines).is_none());
    }

    #[test]
    fn asks_the_newest_app_with_the_same_protocol() {
        let mut clients = Clients::default();
        let (old_app, mut old_lines) = outbox();
        let (new_app, mut new_lines) = outbox();
        let (mismatched_app, mut mismatched_lines) = outbox();
        clients.add(1, ClientKind::App, true, old_app);
        clients.add(2, ClientKind::App, true, new_app);
        clients.add(3, ClientKind::App, false, mismatched_app);
        let reply = clients.ask_newest_app("app.show_session", json!({"session": "1"}));
        assert!(reply.is_some());
        assert!(matches!(
            next_message(&mut new_lines),
            Some(Message::Request(_))
        ));
        assert!(next_message(&mut old_lines).is_none());
        assert!(next_message(&mut mismatched_lines).is_none());
    }

    #[test]
    fn asks_no_one_without_an_app() {
        let mut clients = Clients::default();
        let (cli, _cli_lines) = outbox();
        clients.add(1, ClientKind::Cli, true, cli);
        assert!(
            clients
                .ask_newest_app("app.show_session", json!({}))
                .is_none()
        );
    }

    #[test]
    fn hands_the_app_reply_to_the_waiting_request() {
        let mut clients = Clients::default();
        let (app, mut app_lines) = outbox();
        clients.add(1, ClientKind::App, true, app);
        let mut reply = clients
            .ask_newest_app("app.show_session", json!({}))
            .unwrap();
        let Some(Message::Request(request)) = next_message(&mut app_lines) else {
            panic!("the app got no request");
        };
        clients.deliver(1, Response::success(request.id, json!({})));
        assert_eq!(reply.try_recv().unwrap(), Outcome::Success(json!({})));
    }
}
