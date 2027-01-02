use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tako_protocol::types::StopReason;
use time::OffsetDateTime;
use tokio::net::UnixListener;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::arms::workplace;
use crate::config::Config;
use crate::connection::serve_connection;
use crate::daemon::Daemon;
use crate::error::ServeError;
use crate::notes::trash;
use crate::practice::try_it;
use crate::scratch::removal::{self, SetAside};
use crate::{
    agent_methods, arm_methods, attach_methods, bots, layout, learning, mcp, notifications,
    practice_methods, pull_request_story, pull_requests, save_as_methods, schedules, start,
    storage, terminal_methods, worktrees,
};

const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

pub fn run(config: Config) -> Result<StopReason, ServeError> {
    run_until(config, std::future::pending())
}

pub fn run_until(
    config: Config,
    shutdown: impl Future<Output = ()>,
) -> Result<StopReason, ServeError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(ServeError::Runtime)?
        .block_on(serve(config, shutdown))
}

fn finish_stopped_deletes(home: &Path) {
    let to_delete = removal::left_by_a_stopped_takod(home);
    if !to_delete.is_empty() {
        tokio::task::spawn_blocking(|| to_delete.into_iter().for_each(SetAside::delete));
    }
}

fn remove_old_deleted_notes(home: PathBuf) {
    tokio::task::spawn_blocking(move || {
        let today = OffsetDateTime::now_utc().date();
        if let Err(error) = trash::remove_old(&home, today) {
            tracing::warn!(%error, "can't remove old deleted notes");
        }
    });
}

pub async fn serve(
    config: Config,
    shutdown: impl Future<Output = ()>,
) -> Result<StopReason, ServeError> {
    let home = config.home.clone();
    let is_new_home = !home.exists();
    start::prepare_home(&home)?;
    let _lock = start::take_lock(&home)?;
    layout::create(&home)?;
    finish_stopped_deletes(&home);
    tokio::spawn(try_it::clear(try_it::left_by_a_stopped_takod(&home)));
    remove_old_deleted_notes(home.clone());
    let listener = start::bind_socket(&home)?;
    let daemon = Arc::new(Daemon::new(config));
    daemon.load_sessions();
    bots::run::left_by_a_stopped_takod(&daemon);
    workplace::list_folders_of_every_session(&daemon).await;
    worktrees::record::keep_missing(&daemon).await;
    save_as_methods::settle_stopped_saves(&daemon);
    attach_methods::start(&daemon);
    let _storage = storage::start(&daemon, is_new_home);
    agent_methods::start(&daemon);
    worktrees::follow::start(&daemon);
    pull_requests::poll::start(&daemon);
    pull_request_story::start(&daemon);
    let _mcp = mcp::server::start(&daemon).await;
    learning::after_a_restart(&daemon);
    schedules::watch::start(&daemon);
    bots::line::start(&daemon);
    practice_methods::count_on_each_new_day(&daemon);
    notifications::start(&daemon);
    let checking = Arc::clone(&daemon);
    tokio::spawn(async move { bots::confine::state(&checking).await });
    let mut connections = JoinSet::new();
    let reason = accept_until_stopped(&daemon, &listener, &mut connections, shutdown).await;
    drop(listener);
    tokio::join!(
        arm_methods::stop_every_arm(&daemon),
        pull_requests::check::stop_all(&daemon),
        daemon.language_servers().stop_all(),
        daemon.ghost_predictions().stop_all(),
        daemon.practice_words().stop(),
        daemon.memory_cleanup().stop(),
        daemon.practice_tries().stop_all(),
        schedules::run::stop_all(&daemon),
    );
    terminal_methods::end_all(&daemon).await;
    attach_methods::until_all_are_saved(&daemon).await;
    start::remove_socket(&home);
    let _ = timeout(FLUSH_TIMEOUT, connections.join_all()).await;
    Ok(reason)
}

async fn accept_until_stopped(
    daemon: &Arc<Daemon>,
    listener: &UnixListener,
    connections: &mut JoinSet<()>,
    shutdown: impl Future<Output = ()>,
) -> StopReason {
    let mut stop = daemon.subscribe_stop();
    let mut shutdown = std::pin::pin!(shutdown);
    let mut shutdown_asked = false;
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    connections.spawn(serve_connection(Arc::clone(daemon), stream));
                }
                Err(error) => tracing::warn!(%error, "can't accept a connection"),
            },
            () = &mut shutdown, if !shutdown_asked => {
                shutdown_asked = true;
                daemon.stop(StopReason::StopAll);
            }
            reason = wait_for_stop(&mut stop) => return reason,
        }
    }
}

async fn wait_for_stop(stop: &mut watch::Receiver<Option<StopReason>>) -> StopReason {
    match stop.wait_for(Option::is_some).await {
        Ok(reason) => reason.unwrap_or(StopReason::StopAll),
        Err(_) => StopReason::StopAll,
    }
}
