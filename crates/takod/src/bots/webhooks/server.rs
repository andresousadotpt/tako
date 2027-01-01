use std::convert::Infallible;
use std::io;
use std::net::Ipv4Addr;
use std::sync::{Arc, Weak};
use std::time::Duration;

use bytes::Bytes;
use http::header::CONTENT_TYPE;
use http::{HeaderMap, HeaderValue, Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::Body;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use serde_json::Value;
use tako_protocol::bot::StartedBy;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::task::AbortHandle;
use tokio::time::timeout;

use super::{Receiver, event, secret_of, signature};
use crate::bots::changed;
use crate::daemon::Daemon;
use crate::only_holder::close_unless_only_holder;
use crate::timer::{Signed, Taken};

const PATH: &str = "/github/";
const MOST_BYTES: usize = 25 * 1024 * 1024;
const MOST_AT_ONCE: usize = 4;
const LONGEST: Duration = Duration::from_secs(10);
const LONGEST_DELIVERY_ID: usize = 100;
const JSON: &str = "application/json";
const PING: &str = "ping";
const SIGNATURE: &str = "x-hub-signature-256";
const DELIVERY: &str = "x-github-delivery";
const EVENT: &str = "x-github-event";

type Reply = Response<Full<Bytes>>;
type Answer = (StatusCode, &'static str);

const NO_SUCH_BOT: Answer = (StatusCode::NOT_FOUND, "No bot listens here.");
const ONLY_POST: Answer = (StatusCode::METHOD_NOT_ALLOWED, "Send a POST.");
const WRONG_SIGNATURE: Answer = (StatusCode::UNAUTHORIZED, "The signature is wrong.");
const TOO_LARGE: Answer = (StatusCode::PAYLOAD_TOO_LARGE, "At most 25 MB.");
const NOT_WHOLE: Answer = (StatusCode::BAD_REQUEST, "The request isn't whole.");
const NOT_JSON: Answer = (
    StatusCode::UNSUPPORTED_MEDIA_TYPE,
    "Set the content type of the webhook to application/json.",
);
const PONG: Answer = (StatusCode::OK, "tako hears you.");
const AGAIN: Answer = (StatusCode::CONFLICT, "This delivery came before.");
const NOT_FOR_IT: Answer = (StatusCode::OK, "The bot doesn't wait for this.");
const PAUSED: Answer = (StatusCode::SERVICE_UNAVAILABLE, "The bot is paused.");
const NOT_SAVED: Answer = (
    StatusCode::INTERNAL_SERVER_ERROR,
    "tako can't save the event.",
);
const ACCEPTED: Answer = (StatusCode::ACCEPTED, "The bot gets it.");

pub fn url(port: u16, id: &str) -> String {
    format!("http://{}:{port}{PATH}{id}", Ipv4Addr::LOCALHOST)
}

pub async fn start(daemon: &Arc<Daemon>, port: u16) -> io::Result<AbortHandle> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let accepting = tokio::spawn(accept(listener, Arc::downgrade(daemon)));
    Ok(accepting.abort_handle())
}

async fn accept(listener: TcpListener, daemon: Weak<Daemon>) {
    let room = Arc::new(Semaphore::new(MOST_AT_ONCE));
    while let Ok(permit) = Arc::clone(&room).acquire_owned().await {
        match listener.accept().await {
            Ok((stream, _)) => {
                let Some(daemon) = daemon.upgrade() else {
                    return;
                };
                tokio::spawn(async move {
                    let _ = timeout(LONGEST, serve(stream, daemon)).await;
                    drop(permit);
                });
            }
            Err(error) => tracing::warn!(%error, "can't accept a webhook"),
        }
    }
}

async fn serve(stream: TcpStream, daemon: Arc<Daemon>) {
    let Some(stream) = close_unless_only_holder(stream).await else {
        return;
    };
    let answer = service_fn(move |request| {
        let daemon = Arc::clone(&daemon);
        async move { Ok::<_, Infallible>(respond(&daemon, request).await) }
    });
    let served = http1::Builder::new()
        .keep_alive(false)
        .serve_connection(TokioIo::new(stream), answer)
        .await;
    if let Err(error) = served {
        tracing::debug!(%error, "a webhook connection ended");
    }
}

async fn respond<B>(daemon: &Arc<Daemon>, request: Request<B>) -> Reply
where
    B: Body<Data = Bytes>,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let (status, text) = answer(daemon, request)
        .await
        .unwrap_or_else(|refused| refused);
    let mut reply = Response::new(Full::new(Bytes::from_static(text.as_bytes())));
    *reply.status_mut() = status;
    reply
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("text/plain"));
    reply
}

async fn answer<B>(daemon: &Arc<Daemon>, request: Request<B>) -> Result<Answer, Answer>
where
    B: Body<Data = Bytes>,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let (head, body) = request.into_parts();
    let id = head.uri.path().strip_prefix(PATH).ok_or(NO_SUCH_BOT)?;
    let receiver = daemon.bots().webhooks.receiver(id).ok_or(NO_SUCH_BOT)?;
    if head.method != Method::POST {
        return Err(ONLY_POST);
    }
    let signature = text(&head.headers, SIGNATURE).ok_or(WRONG_SIGNATURE)?;
    let body = whole(body).await?;
    if !is_signed(daemon, id, &body, signature).await {
        return Err(WRONG_SIGNATURE);
    }
    let content_type = text(&head.headers, CONTENT_TYPE.as_str()).unwrap_or_default();
    if !content_type.starts_with(JSON) {
        return Err(NOT_JSON);
    }
    let payload = serde_json::from_slice(&body).map_err(|_| NOT_JSON)?;
    let name = text(&head.headers, EVENT).ok_or(NOT_WHOLE)?;
    let delivery = text(&head.headers, DELIVERY)
        .filter(|delivery| delivery.len() <= LONGEST_DELIVERY_ID)
        .ok_or(NOT_WHOLE)?;
    let signed = Signed {
        delivery,
        signature,
    };
    take(daemon, &receiver, signed, (name, &payload))
}

fn take(
    daemon: &Daemon,
    receiver: &Receiver,
    signed: Signed,
    (name, payload): (&str, &Value),
) -> Result<Answer, Answer> {
    let Receiver { key, bot, events } = receiver;
    let now = daemon.config().clock.now().timestamp();
    if name == PING {
        daemon.timer().reach_webhook(key, now);
        changed(daemon);
        return Ok(PONG);
    }
    let waits_for_it = events.iter().any(|event| event == name);
    if !waits_for_it || event::is_about_a_branch_of(bot, payload) {
        return Ok(NOT_FOR_IT);
    }
    let started_by = StartedBy::Webhook {
        events: vec![event::read(name, payload)],
        left_out: 0,
    };
    let taken = {
        let mut timer = daemon.timer();
        if timer.paused(key).is_some() {
            return Err(PAUSED);
        }
        timer.take_delivery(key, signed, started_by, now)
    };
    let taken = taken.map_err(|error| {
        tracing::error!(%error, "can't save what GitHub sent");
        NOT_SAVED
    })?;
    if taken == Taken::Again {
        return Err(AGAIN);
    }
    changed(daemon);
    Ok(ACCEPTED)
}

async fn whole<B>(body: B) -> Result<Bytes, Answer>
where
    B: Body<Data = Bytes>,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    match Limited::new(body, MOST_BYTES).collect().await {
        Ok(body) => Ok(body.to_bytes()),
        Err(error) if error.is::<LengthLimitError>() => Err(TOO_LARGE),
        Err(_) => Err(NOT_WHOLE),
    }
}

async fn is_signed(daemon: &Daemon, id: &str, body: &Bytes, signature: &str) -> bool {
    let secrets = Arc::clone(&daemon.config().secrets);
    let (id, body, signature) = (id.to_string(), body.clone(), signature.to_string());
    let checked = tokio::task::spawn_blocking(move || {
        secret_of(secrets.as_ref(), &id)
            .is_some_and(|secret| signature::is_right(&secret, &body, &signature))
    });
    checked.await.unwrap_or(false)
}

fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::config::Config;

    const KEY: &str = "issue-triage";

    fn receiver() -> Receiver {
        Receiver {
            key: KEY.to_string(),
            bot: KEY.to_string(),
            events: vec!["issues".to_string()],
        }
    }

    fn sent(daemon: &Daemon, delivery: &str, name: &str, payload: &Value) -> Answer {
        let signed = Signed {
            delivery,
            signature: delivery,
        };
        take(daemon, &receiver(), signed, (name, payload)).unwrap_or_else(|refused| refused)
    }

    fn daemon(home: &tempfile::TempDir) -> Daemon {
        let daemon = Daemon::new(Config::new(home.path().to_path_buf()));
        daemon.timer().webhook_id(KEY).unwrap();
        daemon
    }

    #[test]
    fn only_a_new_event_that_the_bot_waits_for_puts_it_in_line() {
        let home = tempfile::tempdir().unwrap();
        let daemon = daemon(&home);
        let waits = || daemon.timer().waits_in_line(KEY);
        assert_eq!(sent(&daemon, "1", "ping", &json!({})), PONG);
        assert!(daemon.timer().webhook_was_reached(KEY).is_some());
        assert_eq!(sent(&daemon, "2", "push", &json!({})), NOT_FOR_IT);
        let own = json!({ "ref": "refs/heads/tako/issue-triage/one" });
        assert_eq!(sent(&daemon, "3", "issues", &own), NOT_FOR_IT);
        assert!(!waits());
        assert_eq!(sent(&daemon, "4", "issues", &json!({})), ACCEPTED);
        assert!(waits());
        assert_eq!(sent(&daemon, "4", "issues", &json!({})), AGAIN);
    }

    #[test]
    fn a_delivery_to_a_paused_bot_can_come_again() {
        let home = tempfile::tempdir().unwrap();
        let daemon = daemon(&home);
        daemon.timer().pause(KEY, "Too many.".to_string());
        assert_eq!(sent(&daemon, "1", "issues", &json!({})), PAUSED);
        daemon.timer().resume(KEY);
        assert_eq!(sent(&daemon, "1", "issues", &json!({})), ACCEPTED);
    }

    #[tokio::test]
    async fn a_body_has_at_most_githubs_own_limit() {
        let body = |bytes: usize| Full::new(Bytes::from(vec![b' '; bytes]));
        assert!(whole(body(MOST_BYTES)).await.is_ok());
        assert_eq!(whole(body(MOST_BYTES + 1)).await.unwrap_err(), TOO_LARGE);
    }
}
