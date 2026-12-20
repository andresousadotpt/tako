mod events;
mod headers;
mod http;
mod output;
mod remote;
mod sign_in;
mod sse;

use std::env;
use std::io::{self, BufRead, BufReader};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use tako_protocol::home;
use tako_protocol::mcp_server::{
    RELAY_AGENT_VARIABLE, RELAY_HEADERS_VARIABLE, RELAY_SERVER_VARIABLE,
};

use crate::failure::Failure;

use self::output::Output;
use self::remote::Remote;
use self::sign_in::SignInReport;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Sse,
    Http,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayError(pub String);

pub enum Event {
    Message(String),
    InputClosed,
    Failed(RelayError),
}

pub fn run_on_stdio(mode: Mode, url: &str) -> Result<(), Failure> {
    let remote = remote_from_env(url).map_err(|error| Failure::new(error.0))?;
    let input = Box::new(BufReader::new(io::stdin()));
    relay(mode, remote, input, &Output::stdout()).map_err(|error| Failure::new(error.0))
}

pub fn relay(
    mode: Mode,
    remote: Remote,
    input: Box<dyn BufRead + Send>,
    output: &Output,
) -> Result<(), RelayError> {
    let (events, inbox) = mpsc::channel();
    read_input(input, events.clone());
    match mode {
        Mode::Http => http::relay(remote, output, &events, &inbox),
        Mode::Sse => sse::relay(remote, output, &events, &inbox),
    }
}

fn remote_from_env(url: &str) -> Result<Remote, RelayError> {
    let headers = headers::from_json(env::var(RELAY_HEADERS_VARIABLE).ok().as_deref())?;
    let sign_in = SignInReport::from_values(
        home::tako_home(),
        env::var(RELAY_SERVER_VARIABLE).ok(),
        env::var(RELAY_AGENT_VARIABLE).ok(),
    );
    Remote::new(url, headers, sign_in)
}

fn read_input(mut input: Box<dyn BufRead + Send>, events: Sender<Event>) {
    thread::spawn(move || {
        let mut line = String::new();
        loop {
            line.clear();
            match input.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) if line.trim().is_empty() => {}
                Ok(_) => {
                    let message = line.trim_end().to_string();
                    if events.send(Event::Message(message)).is_err() {
                        return;
                    }
                }
            }
        }
        let _ = events.send(Event::InputClosed);
    });
}

fn serve(
    inbox: &Receiver<Event>,
    mut send: impl FnMut(String) -> Result<(), RelayError>,
) -> Result<(), RelayError> {
    for event in inbox {
        match event {
            Event::Message(message) => send(message)?,
            Event::InputClosed => return Ok(()),
            Event::Failed(error) => return Err(error),
        }
    }
    Ok(())
}
