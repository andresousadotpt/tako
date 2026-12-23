#![cfg(all(target_os = "macos", debug_assertions))]

use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixListener;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::arms::rpc_error;
use tako_integration::next_notification_named;
use tako_integration::terminals::{SIZE, TerminalSetup, footprint, wait_until};
use tako_protocol::terminal::GridSize;
use tako_protocol::types::TerminalId;
use tako_protocol::{Client, code, method};

const WAIT_FOR_GO: &str = "until [ -e go ]; do sleep 0.02; done;";
const STALL: Duration = Duration::from_secs(2);
const LONGEST_ANSWER: Duration = Duration::from_secs(1);
const LOG_BYTES: usize = 64 * 1024 * 1024;
const MOST_GROWTH: u64 = 48 * 1024 * 1024;

fn go(setup: &TerminalSetup) {
    fs::write(setup.file("go"), "").unwrap();
}

fn assert_takod_waits_for_no_one(setup: &TerminalSetup) {
    let started = Instant::now();
    setup.app.status().unwrap();
    assert!(
        started.elapsed() < LONGEST_ANSWER,
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn keys_reach_the_shell_and_its_output_comes_back() {
    let setup = TerminalSetup::with_shell(r#"read line; echo "got $line"; read line"#);
    let terminal = setup.open();
    let mut attached = setup.attach(&terminal);
    attached.type_text("hello\n");
    attached.wait_for_rows("the answer", |rows| rows == ["hello", "got hello"]);
}

#[test]
fn attaching_again_shows_what_was_printed_with_no_app() {
    let script = format!("echo one; {WAIT_FOR_GO} echo two; echo > printed; read line");
    let setup = TerminalSetup::with_shell(&script);
    let terminal = setup.open();
    let mut first = setup.attach(&terminal);
    first.wait_for_rows("the first line", |rows| rows == ["one"]);
    drop(first);
    go(&setup);
    wait_until("the second line", || setup.file("printed").exists());
    let mut second = setup.attach(&terminal);
    second.wait_for_rows("both lines", |rows| rows == ["one", "two"]);
}

#[test]
fn a_clear_reaches_the_attached_app_and_the_next_attach() {
    let script = "seq 1 100; printf 'prompt '; read line; echo after; read line";
    let setup = TerminalSetup::with_shell(script);
    let terminal = setup.open();
    let mut attached = setup.attach(&terminal);
    attached.wait_for_rows("the prompt", |rows| {
        rows.last().is_some_and(|row| row == "prompt")
    });
    assert!(attached.lines() > 100);
    setup.app.clear_terminal(&terminal.terminal).unwrap();
    attached.wait_for_rows("the clear", |rows| rows == ["prompt"]);
    assert_eq!(attached.lines(), u64::from(SIZE.rows));
    let mut again = setup.attach(&terminal);
    assert_eq!(again.rows(), ["prompt"]);
    assert_eq!(again.lines(), u64::from(SIZE.rows));
    again.type_text("\n");
    again.wait_for_rows("later output", |rows| rows == ["prompt", "after"]);
}

#[test]
fn an_attach_resizes_the_terminal() {
    let setup = TerminalSetup::with_shell("read line; stty size; read line");
    let terminal = setup.open();
    let size = GridSize {
        columns: 100,
        rows: 30,
        ..SIZE
    };
    let mut attached = setup.attach_with(&terminal, size);
    attached.type_text("\n");
    attached.wait_for_rows("the new size", |rows| {
        rows.iter().any(|row| row == "30 100")
    });
}

#[test]
fn a_new_attach_closes_the_old_channel() {
    let setup = TerminalSetup::with_shell(r#"read line; echo "got $line"; read line"#);
    let terminal = setup.open();
    let mut old = setup.attach(&terminal);
    let mut new = setup.attach(&terminal);
    old.read_to_the_end();
    new.type_text("new\n");
    new.wait_for_rows("the answer", |rows| rows == ["new", "got new"]);
}

#[test]
fn the_last_output_arrives_before_the_channel_closes() {
    let script = format!("{WAIT_FOR_GO} seq 1 40000; echo end; exit 3");
    let setup = TerminalSetup::with_shell(&script);
    let terminal = setup.open();
    let mut attached = setup.attach(&terminal);
    go(&setup);
    attached.read_to_the_end();
    let rows = attached.rows();
    assert_eq!(rows[rows.len() - 2..], ["40000", "end"]);
}

#[test]
fn an_ended_shell_gives_its_last_screen_and_then_closes() {
    let setup = TerminalSetup::with_shell("echo failed; exit 1");
    let terminal = setup.open();
    next_notification_named(&setup.app, method::TERMINAL_EXITED);
    for _ in 0..5 {
        let mut attached = setup.attach(&terminal);
        let _ = attached.keys.write_all(b"typed too late");
        attached.read_to_the_end();
        assert_eq!(attached.rows(), ["failed"]);
    }
}

#[test]
fn a_long_sequence_that_never_ends_doesnt_stop_an_attach() {
    let script = r"echo before; printf '\033]2;'; head -c 200000 /dev/zero | tr '\0' x; echo > printed; read line";
    let setup = TerminalSetup::with_shell(script);
    let terminal = setup.open();
    wait_until("the long title", || setup.file("printed").exists());
    let mut attached = setup.attach(&terminal);
    assert_eq!(attached.rows()[0], "before");
    assert_takod_waits_for_no_one(&setup);
}

#[test]
fn an_attach_needs_a_known_terminal_and_a_usable_size() {
    let setup = TerminalSetup::with_shell("read line");
    let terminal = setup.open();
    let unknown = TerminalId("99".to_string());
    let error = rpc_error(setup.new_app().attach_terminal(&unknown, SIZE));
    assert_eq!(error.code, code::NOT_FOUND);
    let empty = GridSize { columns: 0, ..SIZE };
    let error = rpc_error(setup.new_app().attach_terminal(&terminal.terminal, empty));
    assert_eq!(error.code, code::INVALID_PARAMS);
}

#[test]
fn an_app_that_stops_reading_stops_neither_the_shell_nor_takod() {
    let script = format!(
        "{WAIT_FOR_GO} yes 'a line of a very long log' | head -c {LOG_BYTES}; echo; echo end; echo > printed; read line"
    );
    let setup = TerminalSetup::with_shell(&script);
    let terminal = setup.open();
    let mut stuck = setup.attach(&terminal);
    let before = footprint();
    let started = Instant::now();
    go(&setup);
    let mut most = before;
    while !setup.file("printed").exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the shell waits"
        );
        assert_takod_waits_for_no_one(&setup);
        most = most.max(footprint());
        thread::sleep(Duration::from_millis(10));
    }
    assert!(started.elapsed() >= STALL, "{:?}", started.elapsed());
    assert!(
        most - before < MOST_GROWTH,
        "grew by {} bytes",
        most - before
    );
    stuck.read_to_the_end();
    let mut again = setup.attach(&terminal);
    again.wait_for_rows("the end of the log", |rows| {
        rows.last().is_some_and(|row| row == "end")
    });
}

#[test]
fn a_program_that_never_reads_its_input_doesnt_block_takod() {
    let script = "stty raw -echo; echo ready; while :; do sleep 0.1; done";
    let setup = TerminalSetup::with_shell(script);
    let terminal = setup.open();
    let mut attached = setup.attach(&terminal);
    attached.wait_for_rows("the program", |rows| rows == ["ready"]);
    attached
        .keys
        .set_write_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let typed = attached.keys.write_all(&vec![b'x'; 8 * 1024 * 1024]);
    assert_eq!(typed.unwrap_err().kind(), ErrorKind::WouldBlock);
    assert_takod_waits_for_no_one(&setup);
    let mut again = setup.attach(&terminal);
    assert_eq!(again.rows(), ["ready"]);
    setup.app.close_terminal(&terminal.terminal).unwrap();
    again.read_to_the_end();
}

#[test]
fn takod_answers_a_program_with_no_app_attached() {
    let script = r"stty raw -echo min 0 time 10; printf 'ab\033[6n'; cat > answer; echo > printed; read line";
    let setup = TerminalSetup::with_shell(script);
    setup.open();
    wait_until("the answer", || setup.file("printed").exists());
    assert_eq!(fs::read(setup.file("answer")).unwrap(), b"\x1b[1;3R");
}

#[test]
fn a_program_with_a_copy_of_the_channel_cant_type() {
    let setup = TerminalSetup::with_shell("read line; echo > typed; read line");
    let terminal = setup.open();
    let mut attached = setup.attach(&terminal);
    let copy = OwnedFd::from(attached.keys.try_clone().unwrap());
    let mut program = Command::new("/bin/sh")
        .args(["-c", "echo stolen; cat <&1 >/dev/null"])
        .stdout(Stdio::from(copy))
        .spawn()
        .unwrap();
    wait_until("the end of the channel", || {
        program.try_wait().unwrap().is_some()
    });
    attached.read_to_the_end();
    assert!(!setup.file("typed").exists());
    let mut again = setup.attach(&terminal);
    assert!(again.rows().is_empty());
}

#[test]
fn bytes_read_with_the_attach_result_reach_the_terminal() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("socket");
    let listener = UnixListener::bind(&path).unwrap();
    let takod = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut requests = BufReader::new(stream.try_clone().unwrap()).lines();
        let results = [
            (json!({ "code": "a code" }), ""),
            (json!({}), ""),
            (json!({ "snapshot_bytes": 8 }), "snapshotlive\n{output}"),
        ];
        for (result, after) in results {
            let request: Value = serde_json::from_str(&requests.next().unwrap().unwrap()).unwrap();
            let answer = json!({ "jsonrpc": "2.0", "id": request["id"], "result": result });
            stream
                .write_all(format!("{answer}\n{after}").as_bytes())
                .unwrap();
        }
        requests.next().unwrap().unwrap()
    });
    let channel = Client::connect(&path)
        .unwrap()
        .attach_terminal(&TerminalId("1".to_string()), SIZE)
        .unwrap();
    assert_eq!(channel.snapshot_bytes(), 8);
    let (mut output, mut keys) = channel.split();
    keys.write_all(b"typed\n").unwrap();
    assert_eq!(takod.join().unwrap(), "typed");
    let mut text = String::new();
    output.read_to_string(&mut text).unwrap();
    assert_eq!(text, "snapshotlive\n{output}");
}
