use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::WAIT;

pub const TOKEN: &str = "Bearer tok";
pub const SESSION_ID: &str = "s-1";
pub const SSE_PATH: &str = "/sse";
pub const MESSAGES_PATH: &str = "/messages?session=1";
const AUTHORIZATION: &str = "authorization";
const POLL: Duration = Duration::from_millis(10);

#[derive(Debug, Clone)]
pub struct SeenRequest {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl SeenRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn signed_in(&self) -> bool {
        self.header(AUTHORIZATION) == Some(TOKEN)
    }
}

pub type Handler = Arc<dyn Fn(&SeenRequest, &mut TcpStream) + Send + Sync>;

pub struct TestServer {
    pub url: String,
    seen: Arc<Mutex<Vec<SeenRequest>>>,
}

impl TestServer {
    pub fn seen(&self) -> Vec<SeenRequest> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn streamable_http() -> TestServer {
        TestServer::serve("/mcp", Arc::new(answer_streamable))
    }

    pub fn sse() -> TestServer {
        let stream: Arc<Mutex<Option<Sender<String>>>> = Arc::default();
        TestServer::serve(
            SSE_PATH,
            Arc::new(move |request, connection| answer_sse(request, connection, &stream)),
        )
    }

    pub fn always_unauthorized() -> TestServer {
        TestServer::serve(
            SSE_PATH,
            Arc::new(|_, connection| write_status(connection, "401 Unauthorized", &[])),
        )
    }

    pub fn serve(path: &str, handler: Handler) -> TestServer {
        let listener = TcpListener::bind("127.0.0.1:0").expect("can't bind a test MCP server");
        let url = format!("http://{}{path}", listener.local_addr().unwrap());
        let seen: Arc<Mutex<Vec<SeenRequest>>> = Arc::default();
        let recorded = Arc::clone(&seen);
        thread::spawn(move || {
            for connection in listener.incoming().flatten() {
                let handler = Arc::clone(&handler);
                let recorded = Arc::clone(&recorded);
                thread::spawn(move || serve_connection(connection, &handler, &recorded));
            }
        });
        TestServer { url, seen }
    }
}

fn serve_connection(
    mut connection: TcpStream,
    handler: &Handler,
    recorded: &Mutex<Vec<SeenRequest>>,
) {
    let Some(request) = read_request(&connection) else {
        return;
    };
    recorded
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(request.clone());
    handler(&request, &mut connection);
}

fn read_request(connection: &TcpStream) -> Option<SeenRequest> {
    let mut reader = BufReader::new(connection.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut words = line.split_whitespace();
    let method = words.next()?.to_string();
    let path = words.next()?.to_string();
    let mut headers = Vec::new();
    loop {
        line.clear();
        reader.read_line(&mut line).ok()?;
        let header = line.trim_end();
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':')?;
        headers.push((name.trim().to_string(), value.trim().to_string()));
    }
    let mut request = SeenRequest {
        method,
        path,
        headers,
        body: String::new(),
    };
    let length: usize = request
        .header("content-length")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    request.body = String::from_utf8(body).ok()?;
    Some(request)
}

fn answer_streamable(request: &SeenRequest, connection: &mut TcpStream) {
    if !request.signed_in() {
        return write_status(connection, "401 Unauthorized", &[]);
    }
    if request.method == "DELETE" {
        return write_status(connection, "200 OK", &[]);
    }
    let message: Value = serde_json::from_str(&request.body).unwrap_or_default();
    match message["method"].as_str() {
        Some("initialize") => {
            let reply = json!({ "jsonrpc": "2.0", "id": message["id"], "result": { "protocolVersion": "2025-11-25" } });
            let body = serde_json::to_string_pretty(&reply).unwrap();
            write_reply(
                connection,
                "application/json",
                &[("Mcp-Session-Id", SESSION_ID)],
                &body,
            );
        }
        Some("tools/list") => {
            let progress =
                json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": {} });
            let reply = json!({ "jsonrpc": "2.0", "id": message["id"], "result": { "tools": [] } });
            let body = format!(": opened\n\nevent: message\ndata: {progress}\n\ndata: {reply}\n\n");
            write_reply(connection, "text/event-stream", &[], &body);
        }
        _ => write_status(connection, "202 Accepted", &[]),
    }
}

fn answer_sse(
    request: &SeenRequest,
    connection: &mut TcpStream,
    stream: &Mutex<Option<Sender<String>>>,
) {
    if !request.signed_in() {
        return write_status(connection, "401 Unauthorized", &[]);
    }
    if request.method == "GET" {
        let (sender, messages) = mpsc::channel();
        *stream.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
        return stream_events(connection, &messages);
    }
    let message: Value = serde_json::from_str(&request.body).unwrap_or_default();
    if let Some(id) = message.get("id") {
        let reply = json!({ "jsonrpc": "2.0", "id": id, "result": { "echo": message["method"] } });
        if let Some(sender) = stream
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            let _ = sender.send(reply.to_string());
        }
    }
    write_status(connection, "202 Accepted", &[]);
}

fn stream_events(connection: &mut TcpStream, messages: &Receiver<String>) {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
    let endpoint = format!("event: endpoint\ndata: {MESSAGES_PATH}\n\n");
    if connection
        .write_all(format!("{head}{endpoint}").as_bytes())
        .is_err()
    {
        return;
    }
    for message in messages {
        let event = format!("event: message\ndata: {message}\n\n");
        if connection.write_all(event.as_bytes()).is_err() {
            return;
        }
    }
}

fn write_status(connection: &mut TcpStream, status: &str, headers: &[(&str, &str)]) {
    write_response(connection, status, headers, "");
}

pub fn write_reply(connection: &mut TcpStream, kind: &str, headers: &[(&str, &str)], body: &str) {
    let mut all = vec![("Content-Type", kind)];
    all.extend_from_slice(headers);
    write_response(connection, "200 OK", &all, body);
}

fn write_response(connection: &mut TcpStream, status: &str, headers: &[(&str, &str)], body: &str) {
    let mut response = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        response.push_str(&format!("{name}: {value}\r\n"));
    }
    response.push_str("\r\n");
    response.push_str(body);
    let _ = connection.write_all(response.as_bytes());
}

pub struct RelayRun {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
}

pub struct RelayEnd {
    pub status: ExitStatus,
    pub errors: String,
}

impl RelayRun {
    pub fn start(program: &Path, args: &[String], env: &[(String, String)]) -> RelayRun {
        let mut child = Command::new(program)
            .args(args)
            .envs(env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("can't start the MCP relay");
        let stdout = child.stdout.take().unwrap();
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = sender.send(line);
            }
        });
        RelayRun {
            stdin: child.stdin.take(),
            child,
            lines,
        }
    }

    pub fn from_entry(entry: &Value) -> RelayRun {
        let strings = |list: &Value| -> Vec<String> {
            list.as_array()
                .unwrap()
                .iter()
                .map(|item| item.as_str().unwrap().to_string())
                .collect()
        };
        let env: Vec<(String, String)> = entry["env"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pair| {
                let text = |key: &str| pair[key].as_str().unwrap().to_string();
                (text("name"), text("value"))
            })
            .collect();
        let program = entry["command"].as_str().unwrap();
        RelayRun::start(Path::new(program), &strings(&entry["args"]), &env)
    }

    pub fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().expect("stdin already closed");
        writeln!(stdin, "{message}").expect("can't write to the MCP relay");
    }

    pub fn next_message(&self) -> Value {
        let line = self
            .lines
            .recv_timeout(WAIT)
            .expect("the MCP relay wrote nothing in time");
        serde_json::from_str(&line).unwrap_or_else(|_| panic!("not one JSON line: {line}"))
    }

    pub fn finish(mut self) -> RelayEnd {
        drop(self.stdin.take());
        self.wait_for_exit()
    }

    pub fn wait_for_exit(mut self) -> RelayEnd {
        let started = Instant::now();
        let status = loop {
            if let Some(status) = self.child.try_wait().expect("can't wait for the MCP relay") {
                break status;
            }
            assert!(
                started.elapsed() < WAIT,
                "the MCP relay didn't exit in time"
            );
            thread::sleep(POLL);
        };
        let mut errors = String::new();
        if let Some(mut stderr) = self.child.stderr.take() {
            let _ = stderr.read_to_string(&mut errors);
        }
        RelayEnd { status, errors }
    }
}
