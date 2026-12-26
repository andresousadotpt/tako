use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;
use tako_protocol::folder::{NotPutBack, PutBack, YourChangesData};
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, code};

use crate::arms::write_lock::{WriteLock, Writer};
use crate::arms::{first_write, writes};
use crate::copies::undo::{CantUndo, Done, Redo, Undo, Yours};
use crate::copies::{CantSave, Copies, Save};
use crate::daemon::Daemon;
use crate::params::field;
use crate::sessions::file::{FirstWrite, Undone};
use crate::worktrees::live;

const LONGEST_START: Duration = Duration::from_secs(120);
const MAX_FILES: usize = 100;

struct Job {
    daemon: Arc<Daemon>,
    session: SessionId,
    folder: PathBuf,
    first: FirstWrite,
    copies: Arc<Copies>,
    give_up_at: Instant,
    _lock: WriteLock,
}

pub async fn undo(daemon: Arc<Daemon>, params: Option<Value>) -> Result<PutBack, RpcError> {
    let params = params.as_ref();
    let paths: Option<Vec<String>> = field(params, "paths")?;
    let lose_yours: Option<String> = field(params, "lose_yours")?;
    let keep_yours: bool = field(params, "keep_yours")?;
    let yours = match lose_yours {
        _ if keep_yours => Yours::Keep,
        Some(revision) => Yours::Lose(revision),
        None => Yours::Ask,
    };
    let job = Job::start(&daemon, params).await?;
    job.run(move |job| job.undo(paths.as_deref(), yours)).await
}

pub async fn redo(daemon: Arc<Daemon>, params: Option<Value>) -> Result<PutBack, RpcError> {
    let job = Job::start(&daemon, params.as_ref()).await?;
    job.run(Job::redo).await
}

impl Job {
    async fn start(daemon: &Arc<Daemon>, params: Option<&Value>) -> Result<Job, RpcError> {
        let session: SessionId = field(params, "session")?;
        let folder: PathBuf = field(params, "folder")?;
        daemon.refuse_new_work()?;
        let git = daemon.git().await;
        first_write_in(daemon, &session, &folder)?;
        let lock = writes::lock_for_you(daemon, &folder, Writer::Undo)?;
        let home = &daemon.config().home;
        let copies = daemon
            .copies()
            .of(&git, home, &session, &folder)
            .map_err(|error| cant_save(home, &folder, &CantSave::from(error)))?;
        Ok(Job {
            first: first_write_in(daemon, &session, &folder)?,
            daemon: Arc::clone(daemon),
            session,
            folder,
            copies,
            give_up_at: Instant::now() + LONGEST_START,
            _lock: lock,
        })
    }

    async fn run(
        self,
        work: impl FnOnce(&Job) -> Result<PutBack, RpcError> + Send + 'static,
    ) -> Result<PutBack, RpcError> {
        let (daemon, session, folder) = (
            Arc::clone(&self.daemon),
            self.session.clone(),
            self.folder.clone(),
        );
        daemon.send_started();
        let done = tokio::task::spawn_blocking(move || work(&self)).await;
        daemon.send_ended();
        daemon.worktrees().plan_again();
        let file = daemon.session_file(&session).ok();
        if let Some(target) = file.and_then(|file| live::target_in(&file, &folder))
            && let Err(error) = live::read(&daemon, &target, None).await
        {
            tracing::warn!(%error, "can't read a folder after an undo");
        }
        done.unwrap_or_else(|error| Err(RpcError::internal(error.to_string())))
    }

    fn undo(&self, paths: Option<&[String]>, yours: Yours) -> Result<PutBack, RpcError> {
        let earlier = self.first.undone.as_ref();
        let undo = Undo {
            written: self.first.written(),
            paths,
            yours,
            give_up_at: self.give_up_at,
        };
        let done = self.copies.undo(&undo, |before| {
            let undone = goes_on_from(earlier, before);
            self.set_undone(Some(undone.clone()));
            undone.before
        });
        let done = done.map_err(|error| self.refused(error, RpcError::undo_loses_your_changes))?;
        let goes_on = goes_on_from(earlier, &done.before);
        let has_changed_nothing = done.after.as_ref() == Some(&done.before);
        let undone = if has_changed_nothing {
            let is_still_true = |earlier: &&Undone| earlier.after.as_ref() == Some(&done.before);
            earlier.filter(is_still_true).cloned()
        } else {
            Some(after(goes_on, &done))
        };
        self.set_undone(undone);
        Ok(put_back(done))
    }

    fn redo(&self) -> Result<PutBack, RpcError> {
        let undone = self
            .first
            .undone
            .as_ref()
            .ok_or_else(|| RpcError::invalid_request("There's nothing to redo."))?;
        let redo = Redo {
            base: &self.first.commit,
            before: &undone.before,
            after: undone.after.as_deref(),
            made_folders: &undone.made_folders,
            give_up_at: self.give_up_at,
        };
        let starts = || {
            self.set_undone(Some(Undone {
                after: None,
                ..undone.clone()
            }));
        };
        let done = self.copies.redo(&redo, starts).map_err(|error| {
            if matches!(
                error,
                CantUndo::YourChanges { .. } | CantUndo::NothingToGoBackTo(_)
            ) {
                self.set_undone(None);
            }
            self.refused(error, RpcError::redo_loses_your_changes)
        })?;
        let is_over = done.not_put_back.is_empty() || done.after.as_ref() == Some(&undone.before);
        self.set_undone((!is_over).then(|| after(undone.clone(), &done)));
        Ok(put_back(done))
    }

    fn set_undone(&self, undone: Option<Undone>) {
        self.daemon.change_session(&self.session, |file| {
            if let Some(first) = file.first_write_in_mut(&self.folder) {
                first.undone = undone;
            }
        });
    }

    fn refused(&self, error: CantUndo, loses: fn(YourChangesData) -> RpcError) -> RpcError {
        match error {
            CantUndo::CantSave(error) => {
                cant_save(&self.daemon.config().home, &self.folder, &error)
            }
            CantUndo::NothingToGoBackTo(save) => self.nothing_to_go_back_to(&save),
            CantUndo::TooSlow => RpcError::internal(
                "Undo took too long to get ready, so tako changed nothing. Try again.",
            ),
            CantUndo::YourChanges {
                mut files,
                after,
                revision,
            } => {
                let more_files = cut(&mut files);
                let last_write = self.first.last_write.as_ref();
                let last_arm = last_write.map_or(&self.first.arm, |last| &last.arm);
                loses(YourChangesData {
                    files,
                    more_files,
                    after: Some(after.unwrap_or_else(|| last_arm.clone())),
                    revision: Some(revision),
                })
            }
        }
    }

    fn nothing_to_go_back_to(&self, save: &Save) -> RpcError {
        first_write::start_again_after(&self.daemon, &self.session, &self.folder, save);
        RpcError::internal("tako's copies broke, so there's nothing to go back to.")
    }
}

fn first_write_in(
    daemon: &Daemon,
    session: &SessionId,
    folder: &Path,
) -> Result<FirstWrite, RpcError> {
    let file = daemon.session_file(session)?;
    let first = file.first_write_in(folder).cloned();
    first.ok_or_else(|| RpcError::not_found("folder", &folder.to_string_lossy()))
}

fn goes_on_from(earlier: Option<&Undone>, before: &str) -> Undone {
    let is_unfinished =
        |earlier: &&Undone| earlier.is_partial && earlier.after.as_deref() == Some(before);
    let (before, made_folders) = match earlier.filter(is_unfinished) {
        Some(earlier) => (earlier.before.clone(), earlier.made_folders.clone()),
        None => (before.to_string(), Vec::new()),
    };
    Undone {
        before,
        after: None,
        made_folders,
        is_partial: true,
    }
}

fn after(started: Undone, done: &Done) -> Undone {
    let made = done.made_folders.iter();
    let made = made.filter(|folder| folder.to_str().is_some()).cloned();
    Undone {
        made_folders: started.made_folders.into_iter().chain(made).collect(),
        after: done.after.clone(),
        is_partial: !done.not_put_back.is_empty(),
        before: started.before,
    }
}

fn put_back(done: Done) -> PutBack {
    let (mut files, mut not_put_back): (Vec<String>, Vec<NotPutBack>) =
        (done.files, done.not_put_back);
    PutBack {
        more_files: cut(&mut files),
        more_not_put_back: cut(&mut not_put_back),
        files,
        not_put_back,
    }
}

fn cut<T>(rows: &mut Vec<T>) -> u32 {
    let more = rows.len().saturating_sub(MAX_FILES);
    rows.truncate(MAX_FILES);
    u32::try_from(more).unwrap_or(u32::MAX)
}

fn cant_save(home: &Path, folder: &Path, error: &CantSave) -> RpcError {
    let is_gone = matches!(
        error,
        CantSave::Failed(crate::git::GitError::Files(error))
            if error.kind() == io::ErrorKind::NotFound
    );
    if is_gone {
        return RpcError::new(code::CANT_SAVE_A_COPY, "The folder is gone.");
    }
    RpcError::new(code::CANT_SAVE_A_COPY, writes::message(home, folder, error))
}
