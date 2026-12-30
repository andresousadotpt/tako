use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use serde_json::Value;
use tako_platform::account::Account;
use tako_platform::caller::AuditToken;
use tako_protocol::arm::ArmId;
use tako_protocol::terminal::{
    CantStartShellData, GridSize, MAX_TERMINALS, Terminal, TerminalChanged, TerminalColors,
    TerminalExited, TerminalListResult, TerminalStart,
};
use tako_protocol::types::{Empty, SessionId, StopReason, TerminalId};
use tako_protocol::{RpcError, method};
use tokio::io::BufReader;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::task::JoinError;

use crate::arm_terminal;
use crate::arms::attach::Owner;
use crate::daemon::Daemon;
use crate::params::field;
use crate::scratch::{self, ceiling};
use crate::sessions::file::SessionFile;
use crate::sign_in;
use crate::terminals::shell::{login_shell, reason, title_of};
use crate::terminals::{
    self, Attach, Change, Command, Connected, Leftovers, Listener, Opened, Origin, Place, Start,
};

pub async fn open(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Terminal, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    let size = usable_size(params.as_ref())?;
    let start: TerminalStart = field(params.as_ref(), "start")?;
    refuse_when_stopping(&daemon)?;
    let file = daemon.session_file(&session)?;
    let terminal = match start {
        TerminalStart::Shell { folder } => open_shell(&daemon, &file, size, folder).await?,
        TerminalStart::Arm { arm } => {
            arm_terminal::open(&daemon, session.clone(), size, &arm).await?
        }
        TerminalStart::SignIn { agent } => {
            sign_in::open(&daemon, session.clone(), size, &agent).await?
        }
    };
    if let Err(error) = still_wanted(&daemon, &session) {
        daemon.terminals().close(&terminal.terminal);
        end(&daemon, &[terminal.terminal]).await;
        return Err(error);
    }
    notify_list_changed(&daemon, &session);
    Ok(terminal)
}

async fn open_shell(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    size: GridSize,
    folder: PathBuf,
) -> Result<Terminal, RpcError> {
    let home = &daemon.config().home;
    scratch::require(home, file)?;
    require_folder(file, &folder)?;
    let place = reserve(daemon)?;
    let mut shell = shell_in(daemon, folder.clone()).await?;
    shell
        .command
        .env
        .extend(ceiling::for_programs_in(home, file));
    let opened = start_program(daemon, size, shell).await?;
    let session = file.session.clone();
    let listener = listener(daemon, place.terminal(), session.clone(), None);
    let origin = Origin {
        session,
        folder,
        cli: None,
    };
    Ok(place.take(origin, opened, listener))
}

pub fn reserve(daemon: &Daemon) -> Result<Place<'_>, RpcError> {
    daemon
        .terminals()
        .reserve()
        .ok_or_else(|| RpcError::too_many_terminals(MAX_TERMINALS))
}

pub fn list(daemon: &Daemon, params: Option<&Value>) -> Result<TerminalListResult, RpcError> {
    let session: SessionId = field(params, "session")?;
    daemon.session_file(&session)?;
    Ok(TerminalListResult {
        terminals: daemon.terminals().list(&session),
    })
}

pub struct AttachRequest {
    request: u64,
    app: AuditToken,
    terminal: TerminalId,
    size: GridSize,
}

pub fn attach(
    daemon: &Daemon,
    request: u64,
    app: AuditToken,
    params: Option<&Value>,
) -> Result<AttachRequest, RpcError> {
    let terminal: TerminalId = field(params, "terminal")?;
    let size = usable_size(params)?;
    if daemon.terminals().session_of(&terminal).is_none() {
        return Err(not_found(&terminal));
    }
    Ok(AttachRequest {
        request,
        app,
        terminal,
        size,
    })
}

pub fn hand_over(
    daemon: &Daemon,
    attach: AttachRequest,
    reader: BufReader<OwnedReadHalf>,
    writer: OwnedWriteHalf,
) {
    match blocking_socket(reader, writer, attach.app) {
        Ok(connected) => {
            let command = Command::Attach(Attach {
                request: attach.request,
                size: attach.size,
                connected,
            });
            daemon.terminals().send(&attach.terminal, command);
        }
        Err(error) => tracing::warn!(%error, "can't hand a connection to a terminal"),
    }
}

fn blocking_socket(
    reader: BufReader<OwnedReadHalf>,
    writer: OwnedWriteHalf,
    app: AuditToken,
) -> io::Result<Connected> {
    let read_ahead = reader.buffer().to_vec();
    let socket = reader
        .into_inner()
        .reunite(writer)
        .map_err(io::Error::other)?
        .into_std()?;
    socket.set_nonblocking(false)?;
    Ok(Connected {
        socket,
        read_ahead,
        app,
    })
}

pub fn resize(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let size = usable_size(params)?;
    send(daemon, params, Command::Resize(size))
}

pub fn clear(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    send(daemon, params, Command::Clear)
}

pub fn set_colors(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let colors = TerminalColors {
        text: field(params, "text")?,
        background: field(params, "background")?,
        cursor: field(params, "cursor")?,
        colors: field(params, "colors")?,
        dark: field(params, "dark")?,
    };
    daemon.terminals().set_colors(colors);
    Ok(Empty {})
}

pub fn close(daemon: &Arc<Daemon>, params: Option<&Value>) -> Result<Empty, RpcError> {
    let terminal: TerminalId = field(params, "terminal")?;
    let session = daemon
        .terminals()
        .close(&terminal)
        .ok_or_else(|| not_found(&terminal))?;
    notify_list_changed(daemon, &session);
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move { end(&daemon, &[terminal]).await });
    Ok(Empty {})
}

pub async fn end_every_one_of(daemon: &Daemon, session: &SessionId) {
    let terminals = daemon.terminals().close_every_one_of(session);
    if !terminals.is_empty() {
        notify_list_changed(daemon, session);
        end(daemon, &terminals).await;
    }
}

pub async fn end_all(daemon: &Daemon) {
    let terminals = daemon.terminals().close_all();
    end(daemon, &terminals).await;
    daemon.terminals().until_all_have_ended().await;
}

async fn end(daemon: &Daemon, terminals: &[TerminalId]) {
    let arms = daemon.terminals().arms_in(terminals);
    daemon.terminals().end(terminals).await;
    for (arm, terminal) in arms {
        arm_terminal::release(daemon, &arm, &Owner::Terminal(terminal));
    }
}

fn send(daemon: &Daemon, params: Option<&Value>, command: Command) -> Result<Empty, RpcError> {
    let terminal: TerminalId = field(params, "terminal")?;
    if daemon.terminals().send(&terminal, command) {
        Ok(Empty {})
    } else {
        Err(not_found(&terminal))
    }
}

fn usable_size(params: Option<&Value>) -> Result<GridSize, RpcError> {
    let size: GridSize = field(params, "size")?;
    if size.is_usable() {
        Ok(size)
    } else {
        Err(RpcError::invalid_params("size"))
    }
}

fn require_folder(file: &SessionFile, folder: &Path) -> Result<(), RpcError> {
    let is_the_sessions = file.folders.iter().any(|known| known == folder)
        || file.arms.iter().any(|arm| arm.works_in(folder));
    if is_the_sessions && folder.is_dir() {
        Ok(())
    } else {
        Err(RpcError::bad_folder(folder))
    }
}

fn refuse_when_stopping(daemon: &Daemon) -> Result<(), RpcError> {
    daemon.refuse_new_work()?;
    if daemon.terminals().is_stopping() {
        return Err(RpcError::draining(StopReason::StopAll));
    }
    Ok(())
}

fn still_wanted(daemon: &Daemon, session: &SessionId) -> Result<(), RpcError> {
    refuse_when_stopping(daemon)?;
    daemon.session_file(session)?.refuse_during_a_save()
}

async fn shell_in(daemon: &Daemon, folder: PathBuf) -> Result<Start, RpcError> {
    let account = match daemon.config().account.clone() {
        Some(account) => account,
        None => tokio::task::spawn_blocking(Account::own)
            .await
            .map_err(cant_open)?
            .map_err(|error| cant_start(Path::new("your shell"), &error))?,
    };
    Ok(Start {
        title: title_of(&account.shell),
        command: login_shell(account, folder),
        leftovers: Leftovers::GoOn,
    })
}

pub async fn start_program(
    daemon: &Daemon,
    size: GridSize,
    start: Start,
) -> Result<Opened, RpcError> {
    let colors = daemon.terminals().colors();
    let program = start.command.program.clone();
    tokio::task::spawn_blocking(move || terminals::open(size, colors, start))
        .await
        .map_err(cant_open)?
        .map_err(|error| cant_start(&program, &error))
}

fn cant_open(error: JoinError) -> RpcError {
    RpcError::internal(format!("Can't open a terminal: {error}"))
}

fn cant_start(command: &Path, error: &io::Error) -> RpcError {
    RpcError::cant_start_shell(CantStartShellData {
        command: command.to_path_buf(),
        reason: reason(error),
    })
}

pub fn listener(
    daemon: &Arc<Daemon>,
    terminal: TerminalId,
    session: SessionId,
    arm: Option<ArmId>,
) -> Listener {
    let daemon: Weak<Daemon> = Arc::downgrade(daemon);
    Box::new(move |change| {
        let Some(daemon) = daemon.upgrade() else {
            return;
        };
        if let (Change::Ended(_), Some(arm)) = (change, &arm) {
            arm_terminal::release(&daemon, arm, &Owner::Terminal(terminal.clone()));
        }
        if daemon.terminals().session_of(&terminal).is_none() {
            return;
        }
        if let Change::Ended(exit) = change {
            let terminal = terminal.clone();
            daemon.notify_apps(method::TERMINAL_EXITED, TerminalExited { terminal, exit });
        }
        notify_list_changed(&daemon, &session);
    })
}

fn notify_list_changed(daemon: &Daemon, session: &SessionId) {
    daemon.notify_apps(
        method::TERMINAL_CHANGED,
        TerminalChanged {
            session: session.clone(),
            terminals: daemon.terminals().list(session),
        },
    );
    daemon.notify_status_changed();
}

fn not_found(terminal: &TerminalId) -> RpcError {
    RpcError::not_found("terminal", &terminal.0)
}
