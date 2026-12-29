use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::scratch::{
    CantSaveThereData, ScratchSaveAsParams, ScratchSaveAsResult, WhyNotThere,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tokio::time::timeout;

use crate::arms::attach::arm_works;
use crate::arms::old_thread;
use crate::arms::workplace;
use crate::arms::write_lock::Writer;
use crate::arms::{self, writes};
use crate::comeback_methods;
use crate::copies;
use crate::daemon::Daemon;
use crate::error::without_code;
use crate::folder_id;
use crate::params::field;
use crate::plain_folders;
use crate::scratch;
use crate::scratch::save_as::{self, CantSaveAs, LeftOff, Move, Saving};
use crate::session_methods::{self, identify_folders, in_background};
use crate::sessions::file::SessionFile;
use crate::trust_methods;
use crate::worktrees::live;

const LONGEST_COMEBACK: Duration = Duration::from_secs(60);

struct Save {
    file: SessionFile,
    scratch: PathBuf,
    real_scratch: PathBuf,
    to: PathBuf,
}

pub async fn save_as(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<ScratchSaveAsResult, RpcError> {
    let params = ScratchSaveAsParams {
        session: field(params.as_ref(), "session")?,
        to: field(params.as_ref(), "to")?,
    };
    daemon.refuse_new_work()?;
    daemon.session_file(&params.session)?;
    let turn = daemon.pull_requests().turn(&params.session);
    let _no_delete = turn.lock().await;
    daemon.send_started();
    let saved = save_with_no_delete(&daemon, &params).await;
    daemon.send_ended();
    saved.map(|()| ScratchSaveAsResult { folder: params.to })
}

async fn save_with_no_delete(
    daemon: &Arc<Daemon>,
    params: &ScratchSaveAsParams,
) -> Result<(), RpcError> {
    let home = daemon.config().home.clone();
    let file = daemon.session_file(&params.session)?;
    let scratch = scratch::own_folder(&home, &file)
        .ok_or_else(|| RpcError::invalid_request("This session has no scratch folder."))?;
    scratch::require(&home, &file)?;
    for record in &file.arms {
        daemon.arms().until_saved(&record.arm).await;
    }
    let save = Save {
        real_scratch: fs::canonicalize(&scratch).map_err(|error| cant_save(&error))?,
        scratch,
        to: params.to.clone(),
        file,
    };
    refuse_busy(daemon, &save)?;
    let planned = plan(daemon, &save).await?;
    let ran = daemon.arms().of_session(&params.session);
    load_threads(daemon, &save.file).await;
    refuse_busy(daemon, &save)?;
    let lock = writes::lock_for_you(daemon, &save.scratch, Writer::SaveAsAFolder)?;
    daemon.change_session_if_written(&params.session, |file| {
        file.saving = Some(planned.saving().clone());
    })?;
    let folders = [save.real_scratch.clone()];
    daemon.ghost_predictions().stop_all().await;
    let moved = move_everything(daemon, &save, planned).await;
    drop(lock);
    match &moved {
        Ok(repo) => {
            daemon.language_servers().forget(&folders);
            clean_up(daemon, &save.file).await;
            show_it_is_saved(daemon, &save, repo).await;
        }
        Err(_) => {
            daemon.language_servers().release(&folders);
            daemon.change_session(&params.session, SessionFile::stays_in_its_scratch_folder);
        }
    }
    for arm in ran {
        if let Err(error) = comeback_methods::start_stopped(daemon, &arm).await {
            tracing::warn!(?error, %arm, "can't start an arm again after a save");
        }
    }
    moved.map(drop)
}

async fn plan(daemon: &Arc<Daemon>, save: &Save) -> Result<Move, RpcError> {
    let (planning, session) = (Arc::clone(daemon), save.file.session.clone());
    let to = save.to.clone();
    in_background(move || {
        let config = planning.config();
        let planned = Move::plan(&config.home, &session, &to)?;
        if plain_folders::arms_only_read_in(config, &to) {
            return Err(CantSaveAs::NotThere(WhyNotThere::OnlyReads));
        }
        Ok(planned)
    })
    .await?
    .map_err(|error| refused(&save.to, error))
}

fn refuse_busy(daemon: &Daemon, save: &Save) -> Result<(), RpcError> {
    let file = daemon.session_file(&save.file.session)?;
    let at_work = daemon.arms().working();
    for record in &file.arms {
        daemon.arms().refuse_attached(&record.arm)?;
        if at_work.contains(&record.arm) || !record.queue.is_empty() {
            return Err(arm_works(&record.arm));
        }
    }
    let starting = daemon.arms().of_session(&file.session);
    if let Some(arm) = starting.iter().find(|arm| file.arm(arm).is_none()) {
        return Err(arm_works(arm));
    }
    refuse_a_running_shell(daemon, save)
}

fn refuse_a_running_shell(daemon: &Daemon, save: &Save) -> Result<(), RpcError> {
    let is_there =
        |folder: &Path| folder.starts_with(&save.scratch) || folder.starts_with(&save.real_scratch);
    let running = daemon.terminals().running();
    let runs_there = running
        .iter()
        .any(|terminal| terminal.folder.as_deref().is_some_and(is_there));
    if runs_there {
        Err(RpcError::a_shell_runs_in_the_scratch_folder())
    } else {
        Ok(())
    }
}

async fn load_threads(daemon: &Arc<Daemon>, file: &SessionFile) {
    let lacks_its_thread =
        |arm: &ArmId| daemon.arms().history(arm).is_err() && !daemon.arms().is_running(arm);
    let to_load = moving_arms(daemon, file)
        .into_iter()
        .filter(lacks_its_thread)
        .map(|arm| async move {
            comeback_methods::bring_back(daemon, &arm).await;
            stop_if_it_runs(daemon, &arm).await;
        });
    futures::future::join_all(to_load).await;
}

fn moving_arms(daemon: &Daemon, file: &SessionFile) -> Vec<ArmId> {
    let scratch = scratch::own_folder(&daemon.config().home, file);
    let is_there = file.arms.iter().filter(|record| {
        record.agent_session.is_some() && record.your_folder() == scratch.as_deref()
    });
    is_there.map(|record| record.arm.clone()).collect()
}

async fn stop_if_it_runs(daemon: &Daemon, arm: &ArmId) -> bool {
    let stopped = comeback_methods::stop_to_restart(daemon, arm);
    let _ = timeout(LONGEST_COMEBACK, stopped).await;
    !daemon.arms().is_running(arm)
}

async fn move_everything(
    daemon: &Arc<Daemon>,
    save: &Save,
    planned: Move,
) -> Result<RepoId, RpcError> {
    let session = &save.file.session;
    refuse_busy(daemon, save)?;
    daemon
        .language_servers()
        .hold(std::slice::from_ref(&save.real_scratch))
        .await;
    for arm in daemon.arms().of_session(session) {
        if !stop_if_it_runs(daemon, &arm).await {
            return Err(arm_works(&arm));
        }
    }
    keep_old_threads(daemon, &daemon.session_file(session)?)?;
    workplace::list_folder(daemon, &save.to)
        .await
        .map_err(|error| RpcError::cant_save_the_scratch_folder(&error))?;
    let planned = Arc::new(planned);
    let moving = Arc::clone(&planned);
    let way = in_background(move || {
        moving
            .way()
            .map_err(CantSaveAs::from)
            .and_then(|way| moving.run(way))
    })
    .await?
    .map_err(|error| refused(&save.to, error))?;
    let switched = switch(daemon, session, &save.scratch, &save.to).await;
    let error = match switched {
        Ok(repo) => return Ok(repo),
        Err(error) => error,
    };
    let undone = in_background(move || planned.undo(way)).await?;
    if let Err(undo) = undone {
        tracing::warn!(error = %undo, "a scratch folder can't go back, so its session follows it");
        return follow_the_files(daemon, session, &save.scratch, &save.to).await;
    }
    Err(error)
}

fn keep_old_threads(daemon: &Daemon, file: &SessionFile) -> Result<(), RpcError> {
    let threads: BTreeMap<ArmId, String> = moving_arms(daemon, file)
        .into_iter()
        .map(|arm| {
            let history = daemon.arms().history(&arm).unwrap_or_default();
            (arm, old_thread::end_of(&history))
        })
        .collect();
    let written = daemon.change_session_if_written(&file.session, |file| {
        for record in &mut file.arms {
            record.old_thread = threads.get(&record.arm).cloned();
        }
    });
    written.map(drop)
}

async fn repo_in(daemon: &Arc<Daemon>, folder: &Path) -> Result<RepoId, RpcError> {
    let identified = identify_folders(daemon, vec![folder.to_path_buf()]).await;
    match identified.repo_of(folder) {
        Some(repo) => Ok(repo.clone()),
        None => folder_id::of(folder).map_err(|error| cant_save(&error)),
    }
}

async fn switch(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    scratch: &Path,
    to: &Path,
) -> Result<RepoId, RpcError> {
    let repo = repo_in(daemon, to).await?;
    let moves = |file: &mut SessionFile| file.moves(scratch, to, &repo);
    daemon.change_session_if_written(session, moves)?;
    Ok(repo)
}

async fn follow_the_files(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    scratch: &Path,
    to: &Path,
) -> Result<RepoId, RpcError> {
    let repo = repo_in(daemon, to).await?;
    daemon.change_session(session, |file| file.moves(scratch, to, &repo));
    Ok(repo)
}

async fn clean_up(daemon: &Arc<Daemon>, before: &SessionFile) {
    let session = &before.session;
    let saved = daemon
        .session_file(session)
        .ok()
        .and_then(|file| file.saved);
    let Some(saved) = saved else {
        return;
    };
    for shown in live::everything_shown(before) {
        daemon.worktrees().forget(&shown.shown());
    }
    daemon.forget_scratch_folder_of(before);
    daemon.end_copies_of(session).await;
    let (home, id) = (daemon.config().home.clone(), session.clone());
    let cleaned = in_background(move || delete_what_is_left(&home, &id, &saved)).await;
    match cleaned {
        Ok(Ok(())) => {
            daemon.change_session(session, |file| file.saved = None);
        }
        Ok(Err(error)) => {
            tracing::warn!(%error, %session, "files of a saved scratch folder stay");
        }
        Err(error) => tracing::warn!(?error, "can't clean up after a save"),
    }
}

fn delete_what_is_left(home: &Path, session: &SessionId, saved: &Saving) -> io::Result<()> {
    let store = copies::store_of(home, session, &saved.mark.hash_in(home, session)?);
    if let Err(error) = fs::remove_dir_all(&store)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "can't delete the copies of a saved scratch folder");
    }
    save_as::delete_the_old_one(home, session, &saved.to)
}

async fn show_it_is_saved(daemon: &Arc<Daemon>, save: &Save, repo: &RepoId) {
    daemon.worktrees().plan_again();
    if let Ok(file) = daemon.session_file(&save.file.session) {
        arms::say_it_is_saved(daemon, &file, &save.to);
    }
    let identified = vec![(save.to.clone(), Some(repo.clone()))];
    trust_methods::check_all(Arc::clone(daemon), identified).await;
    let (saving, session) = (Arc::clone(daemon), save.file.session.clone());
    tokio::spawn(async move { plain_folders::save_copies(&saving, &session).await });
}

pub fn settle_stopped_saves(daemon: &Arc<Daemon>) {
    for file in daemon.sessions_with_an_unfinished_save() {
        let daemon = Arc::clone(daemon);
        tokio::spawn(async move { settle(&daemon, file).await });
    }
}

async fn settle(daemon: &Arc<Daemon>, file: SessionFile) {
    let session = file.session.clone();
    if let Some(saving) = file.saving.clone() {
        settle_the_move(daemon, &session, saving).await;
    }
    clean_up(daemon, &file).await;
    session_methods::opened(daemon, session);
}

async fn settle_the_move(daemon: &Arc<Daemon>, session: &SessionId, saving: Saving) {
    let (home, id) = (daemon.config().home.clone(), session.clone());
    let left = saving.clone();
    let left_off = in_background(move || {
        let left_off = save_as::left_off(&left);
        if left_off == LeftOff::BeforeTheMove {
            save_as::undo_what_is_left(&home, &id, &left);
        }
        left_off
    })
    .await;
    match left_off {
        Ok(LeftOff::AfterTheMove) => {
            let scratch = scratch::folder_of(&daemon.config().home, session);
            let followed = follow_the_files(daemon, session, &scratch, &saving.to).await;
            if let Err(error) = followed {
                tracing::warn!(?error, %session, "can't finish a save yet");
            }
        }
        Ok(LeftOff::BeforeTheMove) => {
            daemon.change_session(session, SessionFile::stays_in_its_scratch_folder);
        }
        Err(error) => tracing::warn!(?error, "can't settle a save"),
    }
}

fn refused(to: &Path, error: CantSaveAs) -> RpcError {
    match error {
        CantSaveAs::NotThere(why) => RpcError::cant_save_there(CantSaveThereData {
            to: to.to_path_buf(),
            why,
        }),
        CantSaveAs::Changed => {
            RpcError::cant_save_the_scratch_folder("something in it changed. Try again.")
        }
        CantSaveAs::Files(error) => cant_save(&error),
    }
}

fn cant_save(error: &io::Error) -> RpcError {
    RpcError::cant_save_the_scratch_folder(&without_code(error))
}
