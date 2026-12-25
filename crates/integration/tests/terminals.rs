#![cfg(all(target_os = "macos", debug_assertions))]

use std::fs;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use tako_integration::arms::rpc_error;
use tako_integration::next_notification_named;
use tako_integration::signed_apps::copy;
use tako_integration::terminals::{SIZE, TerminalSetup, wait_until};
use tako_protocol::session::{SessionDeleteParams, SessionDeleteResult};
use tako_protocol::terminal::{
    CantStartShellData, GridSize, TerminalChanged, TerminalExit, TerminalExited,
    TerminalsRunningData, TooManyTerminalsData,
};
use tako_protocol::types::{ClientKind, SessionId, StopReason, TerminalId};
use tako_protocol::{CallError, code, method};

const FAKE_APP: &str = env!("CARGO_BIN_EXE_fake-app");
const WAITS: &str = "echo $$ > pid; while :; do sleep 0.1; done";
const IGNORES_SIGNALS: &str = "trap '' HUP TERM; echo $$ > pid; while :; do sleep 0.1; done";

fn is_alive(process: &str) -> bool {
    let process = process.parse().unwrap();
    unsafe { libc::kill(process, 0) == 0 }
}

#[test]
fn a_terminal_opens_in_the_sessions_folder_and_is_on_the_list() {
    let setup = TerminalSetup::with_shell(WAITS);
    let terminal = setup.open();
    assert_eq!(terminal.session, setup.session);
    assert_eq!(terminal.folder, setup.folder);
    assert_eq!(terminal.title, "test-shell");
    assert_eq!((terminal.arm.clone(), terminal.exit), (None, None));
    setup.wait_for_line("pid");
    assert_eq!(setup.terminals(), std::slice::from_ref(&terminal));
    let second = setup.open();
    assert_ne!(second.terminal, terminal.terminal);
    let listed: Vec<TerminalId> = setup
        .terminals()
        .into_iter()
        .map(|terminal| terminal.terminal)
        .collect();
    assert_eq!(listed, [terminal.terminal, second.terminal]);
}

#[test]
fn status_counts_only_running_shells() {
    let setup = TerminalSetup::with_shell("read line < go; exit 0");
    let made = std::process::Command::new("/usr/bin/mkfifo")
        .arg(setup.file("go"))
        .status();
    assert!(made.unwrap().success());
    let terminal = setup.open();
    let status = setup.app.status().unwrap();
    assert_eq!(status.shells, 1);
    assert_eq!(status.terminals[0].terminal, terminal.terminal);
    assert_eq!(status.terminals[0].session, setup.session);
    let info = setup.app.get_session(&setup.session).unwrap();
    let title = info.title.or_folders(&info.folders);
    assert_eq!(status.terminals[0].session_title, title);
    let repo = info.repos.last().map(|entry| entry.repo.clone());
    assert!(repo.is_some());
    assert_eq!(status.terminals[0].repo, repo);
    fs::write(setup.file("go"), "\n").unwrap();
    next_notification_named(&setup.app, method::TERMINAL_EXITED);
    let status = setup.app.status().unwrap();
    assert_eq!((status.shells, status.terminals), (0, Vec::new()));
}

#[test]
fn status_names_only_your_folders_and_not_the_scratch_folder() {
    let setup = TerminalSetup::with_shell("sleep 60");
    let session = setup.app.open_session(Vec::new()).unwrap().session;
    let scratch = setup.app.get_session(&session).unwrap().scratch.unwrap();
    setup.try_to_open(&session, &scratch).unwrap();
    let title = || {
        setup.app.status().unwrap().terminals[0]
            .session_title
            .clone()
    };
    assert_eq!(title(), None);
    setup
        .app
        .add_folder(&session, setup.folder.clone())
        .unwrap();
    assert_eq!(title().as_deref(), Some("api"));
}

#[test]
fn a_shell_that_exits_stays_on_the_list_with_its_code() {
    let setup = TerminalSetup::with_shell("exit 3");
    let terminal = setup.open();
    let exited = next_notification_named(&setup.app, method::TERMINAL_EXITED);
    let exited: TerminalExited = serde_json::from_value(exited.params.unwrap()).unwrap();
    assert_eq!(exited.terminal, terminal.terminal);
    assert_eq!(exited.exit, TerminalExit::Code(3));
    assert_eq!(setup.terminals()[0].exit, Some(TerminalExit::Code(3)));
    setup.app.close_terminal(&terminal.terminal).unwrap();
    assert!(setup.terminals().is_empty());
}

#[test]
fn a_title_reaches_the_app_and_its_control_characters_dont() {
    let setup = TerminalSetup::with_shell(r"printf '\033]2;npm\trun dev\007'; read line");
    setup.open();
    wait_until("the title", || {
        let changed = next_notification_named(&setup.app, method::TERMINAL_CHANGED);
        let changed: TerminalChanged = serde_json::from_value(changed.params.unwrap()).unwrap();
        let title = &changed.terminals[0].title;
        assert!(!title.contains('\t'));
        title.starts_with("npm") && title.ends_with("run dev")
    });
}

#[test]
fn a_program_with_odd_characters_in_its_name_gets_a_clean_one() {
    let setup = TerminalSetup::with_shell("read line < go; set -m; ./vi* wait");
    let made = std::process::Command::new("/usr/bin/mkfifo")
        .arg(setup.file("go"))
        .status();
    assert!(made.unwrap().success());
    copy(
        Path::new(FAKE_APP),
        &setup.file("vi\u{202e}m\u{1b}[2J\u{61c}"),
    );
    setup.open();
    assert_eq!(setup.terminals()[0].program, None);
    fs::write(setup.file("go"), "\n").unwrap();
    wait_until("the program's name", || {
        setup.terminals()[0].program.as_deref() == Some("vim[2J")
    });
}

#[test]
fn a_resize_reaches_the_program() {
    let script = "trap 'stty size > size' WINCH; echo $$ > pid; while :; do sleep 0.05; done";
    let setup = TerminalSetup::with_shell(script);
    let terminal = setup.open();
    setup.wait_for_line("pid");
    let size = GridSize {
        columns: 132,
        rows: 50,
        ..SIZE
    };
    setup.app.resize_terminal(&terminal.terminal, size).unwrap();
    assert_eq!(setup.wait_for_line("size"), "50 132");
    let empty = GridSize { rows: 0, ..SIZE };
    let error = rpc_error(setup.app.resize_terminal(&terminal.terminal, empty));
    assert_eq!(error.code, code::INVALID_PARAMS);
}

#[test]
fn closing_a_terminal_ends_its_shell_at_once() {
    let setup = TerminalSetup::with_shell(WAITS);
    let terminal = setup.open();
    let process = setup.wait_for_line("pid");
    let started = Instant::now();
    setup.app.close_terminal(&terminal.terminal).unwrap();
    assert!(setup.terminals().is_empty());
    assert_eq!(setup.app.status().unwrap().shells, 0);
    wait_until("the end of the shell", || !is_alive(&process));
    assert!(started.elapsed() < Duration::from_secs(1));
    let error = rpc_error(setup.app.close_terminal(&terminal.terminal));
    assert_eq!(error.code, code::NOT_FOUND);
}

#[test]
fn a_program_that_ignores_sighup_and_sigterm_ends_on_close() {
    let setup = TerminalSetup::with_shell(IGNORES_SIGNALS);
    let terminal = setup.open();
    let process = setup.wait_for_line("pid");
    let started = Instant::now();
    setup.app.close_terminal(&terminal.terminal).unwrap();
    wait_until("the end of the shell", || !is_alive(&process));
    let took = started.elapsed();
    assert!(took > Duration::from_secs(3) && took < Duration::from_secs(6));
}

#[test]
fn stop_all_ends_every_shell_before_takod_quits() {
    let setup = TerminalSetup::with_shell(IGNORES_SIGNALS);
    setup.open();
    let process = setup.wait_for_line("pid");
    assert_eq!(setup.app.stop_all().unwrap().shells, 1);
    assert_eq!(setup.takod.wait_for_exit().unwrap(), StopReason::StopAll);
    assert!(!is_alive(&process));
}

#[test]
fn a_running_shell_doesnt_delay_a_restart() {
    let setup = TerminalSetup::with_shell(WAITS);
    setup.open();
    let process = setup.wait_for_line("pid");
    setup.app.quit_when_idle().unwrap();
    assert_eq!(setup.takod.wait_for_exit().unwrap(), StopReason::Idle);
    assert!(!is_alive(&process));
}

#[test]
fn only_a_folder_of_the_session_can_hold_a_shell() {
    let setup = TerminalSetup::with_shell(WAITS);
    let other = setup.new_folder("other");
    let below = setup.folder.join("src");
    fs::create_dir(&below).unwrap();
    for folder in [other, below, setup.folder.join("..").join("api")] {
        let error = rpc_error(setup.try_to_open(&setup.session, &folder));
        assert_eq!(error.code, code::BAD_FOLDER, "{}", folder.display());
    }
    let unknown = SessionId("nope".to_string());
    let error = rpc_error(setup.try_to_open(&unknown, &setup.folder));
    assert_eq!(error.code, code::NOT_FOUND);
    assert!(setup.terminals().is_empty());
}

#[test]
fn a_shell_that_cant_start_says_why() {
    let setup = TerminalSetup::with_shell(WAITS);
    let shell = setup.folder.parent().unwrap().join("test-shell");
    fs::set_permissions(&shell, Permissions::from_mode(0o600)).unwrap();
    let error = rpc_error(setup.try_to_open(&setup.session, &setup.folder));
    assert_eq!(error.code, code::CANT_START_SHELL);
    assert!(error.message.ends_with("test-shell: permission denied."));
    let data: CantStartShellData = error.data_as().unwrap();
    assert_eq!(data.command.file_name(), shell.file_name());
    assert_eq!(data.reason, "permission denied");
    assert!(setup.terminals().is_empty());
}

#[test]
fn the_51st_terminal_is_refused_until_one_closes() {
    let setup = TerminalSetup::with_shell("read line");
    let first = setup.open();
    for _ in 1..50 {
        setup.open();
    }
    let error = rpc_error(setup.try_to_open(&setup.session, &setup.folder));
    assert_eq!(error.code, code::TOO_MANY_TERMINALS);
    assert_eq!(error.data_as::<TooManyTerminalsData>().unwrap().limit, 50);
    setup.app.close_terminal(&first.terminal).unwrap();
    wait_until("room for one more", || {
        setup.try_to_open(&setup.session, &setup.folder).is_ok()
    });
}

fn delete(setup: &TerminalSetup, end: &[TerminalId]) -> Result<SessionDeleteResult, CallError> {
    setup.app.delete_session(&SessionDeleteParams {
        session: setup.session.clone(),
        discard: Vec::new(),
        delete_anyway: Vec::new(),
        end_terminals: end.to_vec(),
    })
}

#[test]
fn deleting_a_session_asks_about_running_shells_and_then_ends_them() {
    let setup = TerminalSetup::with_shell(WAITS);
    let seen = setup.open();
    let process = setup.wait_for_line("pid");
    let error = rpc_error(delete(&setup, &[]));
    assert_eq!(error.code, code::TERMINALS_RUNNING);
    let data: TerminalsRunningData = error.data_as().unwrap();
    assert_eq!(data.terminals.len(), 1);
    assert_eq!(data.terminals[0].terminal, seen.terminal);
    assert!(data.changes_committed);
    let new = setup.open();
    let error = rpc_error(delete(&setup, std::slice::from_ref(&seen.terminal)));
    assert_eq!(
        error
            .data_as::<TerminalsRunningData>()
            .unwrap()
            .terminals
            .len(),
        2
    );
    assert!(is_alive(&process));
    let both = [seen.terminal, new.terminal];
    delete(&setup, &both).unwrap();
    assert!(!is_alive(&process));
    assert_eq!(setup.app.status().unwrap().shells, 0);
    let error = rpc_error(setup.app.list_terminals(&setup.session));
    assert_eq!(error.code, code::NOT_FOUND);
}

#[test]
fn an_ended_shell_doesnt_stop_a_delete() {
    let setup = TerminalSetup::with_shell("exit 1");
    setup.open();
    next_notification_named(&setup.app, method::TERMINAL_EXITED);
    delete(&setup, &[]).unwrap();
}

#[test]
fn shells_go_on_when_the_app_quits() {
    let setup = TerminalSetup::with_shell(WAITS);
    let terminal = setup.open();
    let process = setup.wait_for_line("pid");
    drop(setup.app);
    let app = setup.takod.connect_as(ClientKind::App);
    let terminals = app.list_terminals(&setup.session).unwrap().terminals;
    assert_eq!(terminals[0].terminal, terminal.terminal);
    assert!(is_alive(&process));
}
