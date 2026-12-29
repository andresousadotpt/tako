use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use bytes::Bytes;
use http::header::{CONTENT_TYPE, WWW_AUTHENTICATE};
use http::{Request, Response, StatusCode};
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full};
use hyper::body::Body;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use super::check::{self, Refusal};
use super::handler::{Caller, TakoServer};
use crate::daemon::Daemon;
use crate::only_holder::close_unless_only_holder;

pub const PATH: &str = "/mcp";

pub type McpService = StreamableHttpService<TakoServer, NeverSessionManager>;
pub type Reply = Response<BoxBody<Bytes, Infallible>>;

pub struct Listening {
    task: JoinHandle<()>,
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub async fn start(daemon: &Arc<Daemon>) -> Option<Listening> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .inspect_err(|error| tracing::warn!(%error, "can't start tako's MCP server"))
        .ok()?;
    let address = listener.local_addr().ok()?;
    daemon.mcp().listening_at(address);
    let service = mcp_service(daemon, address.port());
    let daemon = Arc::clone(daemon);
    let task = tokio::spawn(accept(listener, daemon, service));
    Some(Listening { task })
}

pub fn url(address: SocketAddr) -> String {
    format!("http://{address}{PATH}")
}

pub fn mcp_service(daemon: &Arc<Daemon>, port: u16) -> McpService {
    let config = StreamableHttpServerConfig::default()
        .with_allowed_hosts(check::allowed_hosts(port))
        .enforce_origin_validation()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_sse_keep_alive(None);
    let daemon = Arc::clone(daemon);
    StreamableHttpService::new(
        move || Ok(TakoServer::new(Arc::clone(&daemon))),
        Arc::new(NeverSessionManager::default()),
        config,
    )
}

async fn accept(listener: TcpListener, daemon: Arc<Daemon>, service: McpService) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let connection = serve_connection(stream, Arc::clone(&daemon), service.clone());
                tokio::spawn(connection);
            }
            Err(error) => tracing::warn!(%error, "can't accept an MCP connection"),
        }
    }
}

async fn serve_connection(stream: TcpStream, daemon: Arc<Daemon>, service: McpService) {
    let Some(stream) = close_unless_only_holder(stream).await else {
        return;
    };
    let Ok(address) = stream.local_addr() else {
        return;
    };
    let port = address.port();
    let answer = service_fn(move |request| {
        let daemon = Arc::clone(&daemon);
        let service = service.clone();
        async move { Ok::<_, Infallible>(respond(&daemon, &service, port, request).await) }
    });
    let served = http1::Builder::new()
        .serve_connection(TokioIo::new(stream), answer)
        .await;
    if let Err(error) = served {
        tracing::debug!(%error, "an MCP connection ended");
    }
}

pub async fn respond<B>(
    daemon: &Daemon,
    service: &McpService,
    port: u16,
    mut request: Request<B>,
) -> Reply
where
    B: Body + Send + 'static,
    B::Error: std::fmt::Display,
    B::Data: Send + 'static,
{
    if request.uri().path() != PATH {
        return plain(StatusCode::NOT_FOUND, "tako's MCP server lives at /mcp.");
    }
    match check::check(request.headers(), port, daemon.mcp().tokens()) {
        Ok(grant) => {
            request.extensions_mut().insert(Caller(grant));
            service.handle(request).await
        }
        Err(refusal) => refused(refusal),
    }
}

fn refused(refusal: Refusal) -> Reply {
    let mut reply = plain(refusal.status(), refusal.message());
    if refusal == Refusal::Token {
        reply
            .headers_mut()
            .insert(WWW_AUTHENTICATE, http::HeaderValue::from_static("Bearer"));
    }
    reply
}

fn plain(status: StatusCode, message: &'static str) -> Reply {
    let mut reply = Response::new(Full::new(Bytes::from_static(message.as_bytes())).boxed());
    *reply.status_mut() = status;
    reply
        .headers_mut()
        .insert(CONTENT_TYPE, http::HeaderValue::from_static("text/plain"));
    reply
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::os::fd::AsFd;
    use std::path::PathBuf;
    use std::time::Duration;

    use http::header::{ACCEPT, AUTHORIZATION, HOST, ORIGIN};
    use serde_json::{Value, json};

    use super::*;
    use crate::config::Config;
    use crate::mcp::token::grant_for;

    const PORT: u16 = 49_152;
    const WAIT: Duration = Duration::from_secs(10);
    const OLDER_VERSION: &str = "2025-11-25";
    const CURRENT_VERSION: &str = "2026-07-28";

    struct Server {
        daemon: Arc<Daemon>,
        service: McpService,
        token: String,
    }

    fn server() -> Server {
        let daemon = Arc::new(Daemon::new(Config::new(PathBuf::from("/unused"))));
        let token = daemon.mcp().tokens().issue(grant_for("fake-1")).unwrap();
        let service = mcp_service(&daemon, PORT);
        Server {
            daemon,
            service,
            token,
        }
    }

    fn post(token: Option<&str>, version: &str) -> http::request::Builder {
        let builder = Request::post(PATH)
            .header(HOST, format!("127.0.0.1:{PORT}"))
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json, text/event-stream")
            .header("MCP-Protocol-Version", version);
        match token {
            Some(token) => builder.header(AUTHORIZATION, format!("Bearer {token}")),
            None => builder,
        }
    }

    async fn send(
        server: &Server,
        builder: http::request::Builder,
        body: &Value,
    ) -> (StatusCode, String) {
        let request = builder
            .body(Full::new(Bytes::from(body.to_string())))
            .unwrap();
        let reply = respond(&server.daemon, &server.service, PORT, request).await;
        let status = reply.status();
        let bytes = reply.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    async fn answer_to_a_connection(is_held_twice: bool) -> String {
        let server = server();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut client = std::net::TcpStream::connect_timeout(&address, WAIT).unwrap();
        let (stream, _) = listener.accept().await.unwrap();
        let _copy = is_held_twice.then(|| stream.as_fd().try_clone_to_owned().unwrap());
        client
            .write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .unwrap();
        serve_connection(stream, server.daemon, server.service).await;
        let mut answer = String::new();
        client.read_to_string(&mut answer).unwrap();
        answer
    }

    #[tokio::test]
    async fn takod_answers_only_as_the_only_holder_of_its_end() {
        assert!(
            answer_to_a_connection(false)
                .await
                .starts_with("HTTP/1.1 404")
        );
        #[cfg(target_os = "macos")]
        assert_eq!(answer_to_a_connection(true).await, "");
    }

    async fn call(server: &Server, method: &str, params: Value) -> Value {
        call_on(server, OLDER_VERSION, method, params).await
    }

    async fn call_on(server: &Server, version: &str, method: &str, params: Value) -> Value {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let builder = post(Some(&server.token), version).header("Mcp-Method", method);
        let (status, text) = send(server, builder, &body).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        serde_json::from_str(&text).unwrap()
    }

    fn initialize_params() -> Value {
        json!({
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "1.0" }
        })
    }

    #[tokio::test]
    async fn initialize_returns_the_tokens_context_text_as_instructions() {
        let server = server();
        let reply = call(&server, "initialize", initialize_params()).await;
        assert_eq!(reply["result"]["instructions"], "tako holds your notes.");
        assert_eq!(reply["result"]["serverInfo"]["name"], "tako");
    }

    #[tokio::test]
    async fn discover_returns_the_tokens_context_text_as_instructions() {
        let server = server();
        let meta = json!({
            "io.modelcontextprotocol/protocolVersion": CURRENT_VERSION,
            "io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1.0" },
            "io.modelcontextprotocol/clientCapabilities": {}
        });
        let reply = call_on(
            &server,
            CURRENT_VERSION,
            "server/discover",
            json!({ "_meta": meta }),
        )
        .await;
        assert_eq!(
            reply["result"]["instructions"], "tako holds your notes.",
            "{reply}"
        );
    }

    #[tokio::test]
    async fn tools_list_gives_an_arm_search_and_read() {
        let server = server();
        let reply = call(&server, "tools/list", json!({})).await;
        let names: Vec<&str> = reply["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert_eq!(names, ["search", "read", "learner_get"]);
    }

    #[tokio::test]
    async fn search_answers_even_before_the_index_starts() {
        let server = server();
        let params = json!({ "name": "search", "arguments": { "query": "oauth" } });
        let reply = call(&server, "tools/call", params).await;
        assert_eq!(
            reply["result"]["content"][0]["text"],
            "No results for \"oauth\"."
        );
    }

    #[tokio::test]
    async fn a_request_without_a_token_gets_401() {
        let server = server();
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let (status, _) = send(&server, post(None, OLDER_VERSION), &body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn a_request_with_an_origin_gets_403() {
        let server = server();
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let builder =
            post(Some(&server.token), OLDER_VERSION).header(ORIGIN, "https://example.com");
        let (status, _) = send(&server, builder, &body).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn another_path_gets_404() {
        let server = server();
        let body = json!({});
        let builder = Request::post("/other").header(HOST, format!("127.0.0.1:{PORT}"));
        let (status, _) = send(&server, builder, &body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}
