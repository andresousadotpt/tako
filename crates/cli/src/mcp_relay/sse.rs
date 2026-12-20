use std::io::BufReader;
use std::sync::mpsc::{Receiver, Sender};
use std::thread;

use reqwest::Url;
use reqwest::blocking::Response;
use reqwest::header::ACCEPT;

use super::events::{ENDPOINT, MESSAGE, SseEvents};
use super::output::Output;
use super::remote::{EVENT_STREAM, Remote};
use super::{Event, RelayError, serve};

type Stream = SseEvents<BufReader<Response>>;

pub fn relay(
    remote: Remote,
    output: &Output,
    events: &Sender<Event>,
    inbox: &Receiver<Event>,
) -> Result<(), RelayError> {
    let response = remote.send(remote.get(&remote.url).header(ACCEPT, EVENT_STREAM))?;
    let mut stream = SseEvents::new(BufReader::new(response));
    let endpoint = find_endpoint(&mut stream, &remote.url)?;
    forward_messages(stream, output.clone(), events.clone());
    serve(inbox, |message| {
        remote.send(remote.post(&endpoint, message)).map(drop)
    })
}

fn find_endpoint(stream: &mut Stream, url: &Url) -> Result<Url, RelayError> {
    for event in stream.by_ref() {
        let event = event.map_err(|error| broke_off(&error))?;
        if event.name == ENDPOINT {
            return endpoint_url(url, event.data.trim());
        }
    }
    Err(RelayError(format!("{url} sent no endpoint event.")))
}

pub fn endpoint_url(url: &Url, endpoint: &str) -> Result<Url, RelayError> {
    let joined = url
        .join(endpoint)
        .map_err(|_| RelayError(format!("{url} sent a bad endpoint: {endpoint}.")))?;
    if joined.origin() == url.origin() {
        Ok(joined)
    } else {
        Err(RelayError(format!(
            "{url} sent an endpoint on another host: {joined}. The MCP relay sends your headers only to the server's own host."
        )))
    }
}

fn forward_messages(stream: Stream, output: Output, events: Sender<Event>) {
    thread::spawn(move || {
        let ended = forward_all(stream, &output);
        let _ = events.send(Event::Failed(ended));
    });
}

fn forward_all(stream: Stream, output: &Output) -> RelayError {
    for event in stream {
        match event {
            Ok(event) if event.name == MESSAGE => {
                if let Err(error) = output.write_message(&event.data) {
                    return error;
                }
            }
            Ok(_) => {}
            Err(error) => return broke_off(&error),
        }
    }
    RelayError("The server closed the sse stream.".to_string())
}

fn broke_off(error: &std::io::Error) -> RelayError {
    RelayError(format!("The sse stream broke off: {error}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url() -> Url {
        Url::parse("https://mcp.example.com/sse").unwrap()
    }

    #[test]
    fn a_relative_endpoint_joins_the_url() {
        assert_eq!(
            endpoint_url(&url(), "/messages?session=1")
                .unwrap()
                .as_str(),
            "https://mcp.example.com/messages?session=1"
        );
    }

    #[test]
    fn an_endpoint_on_the_same_host_is_kept() {
        assert_eq!(
            endpoint_url(&url(), "https://mcp.example.com/post")
                .unwrap()
                .as_str(),
            "https://mcp.example.com/post"
        );
    }

    #[test]
    fn an_endpoint_on_another_host_is_refused() {
        let error = endpoint_url(&url(), "https://other.example.com/post").unwrap_err();
        assert!(error.0.contains("on another host"));
    }
}
