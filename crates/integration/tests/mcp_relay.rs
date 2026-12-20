use std::net::TcpListener;
use std::path::Path;

use serde_json::{Value, json};
use tako_integration::remote_mcp::{MESSAGES_PATH, RelayRun, SESSION_ID, TOKEN, TestServer};

const TAKO_CLI: &str = env!("CARGO_BIN_EXE_tako-cli");

fn relay(args: &[&str], url: &str, headers: Option<Value>) -> RelayRun {
    let mut all: Vec<String> = ["mcp", "relay"]
        .iter()
        .chain(args)
        .map(|arg| arg.to_string())
        .collect();
    all.push(url.to_string());
    let env: Vec<(String, String)> = headers
        .map(|headers| ("TAKO_MCP_HEADERS".to_string(), headers.to_string()))
        .into_iter()
        .collect();
    RelayRun::start(Path::new(TAKO_CLI), &all, &env)
}

fn signed_in() -> Option<Value> {
    Some(json!({ "Authorization": TOKEN }))
}

fn request(id: u64, method: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": {} })
}

#[test]
fn http_mode_relays_each_line_and_keeps_the_session_id() {
    let server = TestServer::streamable_http();
    let mut relay = relay(&["--http"], &server.url, signed_in());
    relay.send(&request(1, "initialize"));
    assert_eq!(
        relay.next_message()["result"]["protocolVersion"],
        "2025-11-25"
    );
    relay.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    relay.send(&request(2, "tools/list"));
    assert_eq!(relay.next_message()["method"], "notifications/progress");
    assert_eq!(relay.next_message()["result"], json!({ "tools": [] }));
    let end = relay.finish();
    assert!(end.status.success(), "{}", end.errors);
    let seen = server.seen();
    assert_eq!(seen[0].header("mcp-session-id"), None);
    assert!(
        seen.iter()
            .all(|request| request.header("authorization") == Some(TOKEN))
    );
    let later: Vec<_> = seen.iter().skip(1).collect();
    assert_eq!(later.len(), 3);
    assert!(
        later
            .iter()
            .all(|request| request.header("mcp-session-id") == Some(SESSION_ID))
    );
    assert_eq!(later.last().unwrap().method, "DELETE");
    assert!(
        seen[0]
            .header("accept")
            .unwrap()
            .contains("text/event-stream")
    );
}

#[test]
fn sse_mode_posts_to_the_endpoint_and_writes_each_message() {
    let server = TestServer::sse();
    let mut relay = relay(&[], &server.url, signed_in());
    relay.send(&request(7, "tools/list"));
    assert_eq!(
        relay.next_message(),
        json!({ "jsonrpc": "2.0", "id": 7, "result": { "echo": "tools/list" } })
    );
    relay.send(&request(8, "ping"));
    assert_eq!(relay.next_message()["id"], 8);
    let end = relay.finish();
    assert!(end.status.success(), "{}", end.errors);
    let posts: Vec<_> = server
        .seen()
        .into_iter()
        .filter(|request| request.method == "POST")
        .collect();
    assert_eq!(posts.len(), 2);
    assert!(posts.iter().all(|post| post.path == MESSAGES_PATH));
    assert!(
        posts
            .iter()
            .all(|post| post.header("authorization") == Some(TOKEN))
    );
}

#[test]
fn a_server_that_wants_sign_in_ends_the_relay_with_the_reason() {
    let server = TestServer::streamable_http();
    let mut relay = relay(&["--http"], &server.url, None);
    relay.send(&request(1, "initialize"));
    let end = relay.wait_for_exit();
    assert!(!end.status.success());
    assert!(end.errors.contains("Needs sign-in"), "{}", end.errors);
}

#[test]
fn a_url_the_relay_cant_reach_ends_it_with_the_error() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let url = format!("http://127.0.0.1:{port}/sse");
    let end = relay(&[], &url, None).finish();
    assert!(!end.status.success());
    assert!(end.errors.contains("Can't reach"), "{}", end.errors);
}

#[test]
fn bad_headers_end_the_relay_without_showing_a_value() {
    let server = TestServer::sse();
    let end = relay(&[], &server.url, Some(json!({ "Authorization": 7 }))).finish();
    assert!(!end.status.success());
    assert!(
        end.errors
            .contains("TAKO_MCP_HEADERS must be a JSON object of strings."),
        "{}",
        end.errors
    );
}
