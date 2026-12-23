use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_protocol::socket::SharedSocket;
use tako_protocol::types::ClientKind;
use tako_protocol::{CallError, Client, PROTOCOL, method};

const LONGEST_LIFE: Duration = Duration::from_secs(20);
const PROGRAM_STARTERS: usize = 4;
const BUSY_CONNECTIONS: usize = 20;
const TERMINAL_REQUEST: &str = "terminal.list";
const CHILD_SCRIPT: &str = r#"
printf '{"jsonrpc":"2.0","id":9,"method":"terminal.attach"}\n'
while IFS= read -r answer <&1; do
    case $answer in *'"id":9,'*) break ;; esac
done
printf '%s\n' "$answer" >&2
read line
"#;

const COUNT_SOCKETS: &str = r#"count=0; for file in /dev/fd/*; do [ -S "$file" ] && count=$((count + 1)); done; echo $count"#;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    thread::spawn(|| {
        thread::sleep(LONGEST_LIFE);
        std::process::exit(1);
    });
    match args.as_slice() {
        ["use", socket] => use_terminals(Path::new(socket)),
        ["ask", socket] => print_refusal(Path::new(socket)),
        ["queue", socket] => queue_behind_the_answer(Path::new(socket)),
        ["share", socket] => share_with_a_child(Path::new(socket)),
        ["held-twice", socket] => use_a_connection_that_a_child_holds_too(Path::new(socket)),
        ["busy", socket] => use_terminals_while_programs_start(Path::new(socket)),
        ["children", socket] => count_sockets_of_children(Path::new(socket)),
        ["say", file, line] => say(&PathBuf::from("/dev/fd").join(file), line),
        ["wait"] => thread::sleep(LONGEST_LIFE),
        _ => return ExitCode::from(2),
    }
    ExitCode::SUCCESS
}

fn use_terminals(socket: &Path) {
    let client = Client::connect(socket).unwrap();
    client.hello(ClientKind::App).unwrap();
    for _ in 0..2 {
        let answer: Result<Value, CallError> = client.call_as_app(TERMINAL_REQUEST, &json!({}));
        match answer {
            Ok(_) => println!("ok"),
            Err(CallError::Rpc(error)) => println!("{}", error.code),
            Err(error) => println!("{error}"),
        }
    }
}

fn print_refusal(socket: &Path) {
    let client = Client::connect(socket).unwrap();
    client.hello(ClientKind::App).unwrap();
    match client.call_as_app::<Value>(TERMINAL_REQUEST, &json!({})) {
        Err(CallError::Rpc(error)) => println!("{}", error.message),
        other => println!("{other:?}"),
    }
}

fn say(file: &Path, line: &str) {
    let mut file = File::options().write(true).open(file).unwrap();
    writeln!(file, "{line}").unwrap();
    loop {
        thread::park();
    }
}

fn queue_behind_the_answer(socket: &Path) {
    let mut app = AppConnection::open(socket);
    let code = app.ask(2, method::APP_CHECK_START, json!({}))["result"]["code"].clone();
    let finish = request(3, method::APP_CHECK_FINISH, json!({ "code": code }));
    let queued = request(4, TERMINAL_REQUEST, json!({}));
    app.write(&format!("{finish}{queued}"));
    println!("{}", outcome(&app.read()));
    println!("{}", outcome(&app.read()));
    println!("{}", outcome(&app.ask(5, TERMINAL_REQUEST, json!({}))));
}

fn share_with_a_child(socket: &Path) {
    let mut app = AppConnection::open(socket);
    app.pass_the_check(2);
    let mut child = child_with(app.socket.try_clone().unwrap());
    println!("{}", outcome(&answer_of(&mut child)));
    println!("{}", outcome(&app.ask(5, TERMINAL_REQUEST, json!({}))));
    drop(child.stdin.take());
    child.wait().unwrap();
}

fn use_a_connection_that_a_child_holds_too(socket: &Path) {
    let mut app = AppConnection::open(socket);
    let mut child = Command::new("/bin/cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::from(OwnedFd::from(app.socket.try_clone().unwrap())))
        .spawn()
        .unwrap();
    println!("{}", outcome(&app.pass_the_check(2)));
    println!("{}", outcome(&app.ask(4, TERMINAL_REQUEST, json!({}))));
    child.kill().unwrap();
    child.wait().unwrap();
    println!("{}", outcome(&app.pass_the_check(5)));
    println!("{}", outcome(&app.ask(7, TERMINAL_REQUEST, json!({}))));
}

fn use_terminals_while_programs_start(socket: &Path) {
    let is_done = AtomicBool::new(false);
    thread::scope(|scope| {
        for _ in 0..PROGRAM_STARTERS {
            scope.spawn(|| {
                while !is_done.load(Ordering::Relaxed) {
                    Command::new("/usr/bin/true").status().unwrap();
                }
            });
        }
        for _ in 0..BUSY_CONNECTIONS {
            let started = Instant::now();
            let mut app = AppConnection::open(socket);
            app.pass_the_check(2);
            let answer = outcome(&app.ask(4, TERMINAL_REQUEST, json!({})));
            println!("{answer} {}", started.elapsed().as_millis());
        }
        is_done.store(true, Ordering::Relaxed);
    });
}

fn count_sockets_of_children(socket: &Path) {
    print_sockets_of_child_with(Stdio::null());
    let client = Client::connect(socket).unwrap();
    client.hello(ClientKind::App).unwrap();
    print_sockets_of_child_with(Stdio::null());
    let shared = UnixStream::connect(socket).unwrap();
    print_sockets_of_child_with(Stdio::from(OwnedFd::from(shared)));
    client.ping().unwrap();
}

fn print_sockets_of_child_with(input: Stdio) {
    let status = Command::new("/bin/sh")
        .args(["-c", COUNT_SOCKETS])
        .stdin(input)
        .status()
        .unwrap();
    assert!(status.success());
}

fn child_with(socket: UnixStream) -> Child {
    Command::new("/bin/sh")
        .args(["-c", CHILD_SCRIPT])
        .stdin(Stdio::piped())
        .stdout(Stdio::from(OwnedFd::from(socket)))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn answer_of(child: &mut Child) -> Value {
    let mut answer = String::new();
    let mut output = BufReader::new(child.stderr.take().unwrap());
    output.read_line(&mut answer).unwrap();
    serde_json::from_str(&answer).unwrap()
}

struct AppConnection {
    socket: SharedSocket,
    reader: BufReader<SharedSocket>,
}

impl AppConnection {
    fn open(socket: &Path) -> AppConnection {
        let socket = SharedSocket::connect(socket).unwrap();
        let mut app = AppConnection {
            reader: BufReader::new(socket.clone()),
            socket,
        };
        let hello = json!({ "protocol": PROTOCOL, "client": "app", "version": "0.1.0" });
        app.ask(1, method::HELLO, hello);
        app
    }

    fn pass_the_check(&mut self, id: u64) -> Value {
        let answer = self.ask(id, method::APP_CHECK_START, json!({}));
        let code = answer["result"]["code"].clone();
        self.ask(id + 1, method::APP_CHECK_FINISH, json!({ "code": code }))
    }

    fn ask(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.write(&request(id, method, params));
        self.read()
    }

    fn write(&mut self, text: &str) {
        self.socket.write_all(text.as_bytes()).unwrap();
    }

    fn read(&mut self) -> Value {
        loop {
            let mut line = String::new();
            self.reader.read_line(&mut line).unwrap();
            let message: Value = serde_json::from_str(&line).unwrap();
            if message.get("id").is_some() {
                return message;
            }
        }
    }
}

fn request(id: u64, method: &str, params: Value) -> String {
    let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    format!("{request}\n")
}

fn outcome(answer: &Value) -> String {
    match answer.get("error") {
        Some(error) => error["code"].to_string(),
        None => "ok".to_string(),
    }
}
