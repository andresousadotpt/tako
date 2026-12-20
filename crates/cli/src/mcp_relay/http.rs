use std::io::{BufReader, Read};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use reqwest::blocking::Response;
use reqwest::header::{ACCEPT, HeaderMap, HeaderValue};

use super::events::{MESSAGE, SseEvents};
use super::output::Output;
use super::remote::{EVENT_STREAM, JSON, Remote, content_type};
use super::{Event, RelayError, serve};

pub const SESSION_HEADER: &str = "mcp-session-id";
const ACCEPTS: &str = "application/json, text/event-stream";

#[derive(Clone, Default)]
struct McpSession(Arc<Mutex<Option<HeaderValue>>>);

impl McpSession {
    fn id(&self) -> Option<HeaderValue> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn keep(&self, headers: &HeaderMap) {
        if let Some(id) = headers.get(SESSION_HEADER) {
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(id.clone());
        }
    }
}

pub fn relay(
    remote: Remote,
    output: &Output,
    events: &Sender<Event>,
    inbox: &Receiver<Event>,
) -> Result<(), RelayError> {
    let remote = Arc::new(remote);
    let session = McpSession::default();
    let mut posts = Vec::new();
    serve(inbox, |message| {
        posts.retain(|post: &JoinHandle<()>| !post.is_finished());
        posts.push(start_post(&remote, &session, output, events, message));
        Ok(())
    })?;
    finish_posts(posts, inbox)?;
    end_session(&remote, &session);
    Ok(())
}

fn finish_posts(posts: Vec<JoinHandle<()>>, inbox: &Receiver<Event>) -> Result<(), RelayError> {
    for post in posts {
        let _ = post.join();
    }
    match inbox.try_iter().find_map(|event| match event {
        Event::Failed(error) => Some(error),
        Event::Message(_) | Event::InputClosed => None,
    }) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn start_post(
    remote: &Arc<Remote>,
    session: &McpSession,
    output: &Output,
    events: &Sender<Event>,
    message: String,
) -> JoinHandle<()> {
    let remote = Arc::clone(remote);
    let session = session.clone();
    let output = output.clone();
    let events = events.clone();
    thread::spawn(move || {
        if let Err(error) = post(&remote, &session, &output, message) {
            let _ = events.send(Event::Failed(error));
        }
    })
}

fn post(
    remote: &Remote,
    session: &McpSession,
    output: &Output,
    message: String,
) -> Result<(), RelayError> {
    let mut request = remote.post(&remote.url, message).header(ACCEPT, ACCEPTS);
    if let Some(id) = session.id() {
        request = request.header(SESSION_HEADER, id);
    }
    let response = remote.send(request)?;
    session.keep(response.headers());
    write_reply(response, output)
}

fn write_reply(response: Response, output: &Output) -> Result<(), RelayError> {
    let kind = content_type(&response).to_string();
    if kind.starts_with(EVENT_STREAM) {
        write_events(response, output)
    } else if kind.starts_with(JSON) {
        write_json(response, output)
    } else {
        Ok(())
    }
}

fn write_events(response: Response, output: &Output) -> Result<(), RelayError> {
    for event in SseEvents::new(BufReader::new(response)) {
        let event = event.map_err(|error| RelayError(format!("The reply broke off: {error}.")))?;
        if event.name == MESSAGE {
            output.write_message(&event.data)?;
        }
    }
    Ok(())
}

fn write_json(mut response: Response, output: &Output) -> Result<(), RelayError> {
    let mut body = String::new();
    response
        .read_to_string(&mut body)
        .map_err(|error| RelayError(format!("The reply broke off: {error}.")))?;
    output.write_message(&body)
}

fn end_session(remote: &Remote, session: &McpSession) {
    if let Some(id) = session.id() {
        let _ = remote.send(remote.delete(&remote.url).header(SESSION_HEADER, id));
    }
}
