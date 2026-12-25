use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::agent::PermissionMode;
use tako_protocol::session::{OnlyReads, WhyOnlyReads};
use tako_protocol::types::SessionId;

use crate::arms::first_write;
use crate::config::Config;
use crate::copies::CantSave;
use crate::daemon::Daemon;
use crate::folder_id;
use crate::mode_methods;
use crate::scratch;
use crate::sessions::file::SessionFile;

const BIG_FOLDERS_IN_HOME: [&str; 3] = ["Documents", "Desktop", "Downloads"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainFolder {
    folder: PathBuf,
    is_scratch: bool,
    only_reads: Option<WhyOnlyReads>,
}

pub fn among(config: &Config, file: &SessionFile) -> Vec<PlainFolder> {
    let scratch = scratch::own_folder(&config.home, file);
    file.folders
        .iter()
        .filter(|folder| is_plain(config, folder))
        .map(|folder| PlainFolder {
            folder: folder.clone(),
            is_scratch: scratch.as_ref() == Some(folder),
            only_reads: why_the_session_only_reads(config, file, folder),
        })
        .collect()
}

fn is_plain(config: &Config, folder: &Path) -> bool {
    folder_id::identify(&config.git, &config.home, folder).is_some_and(|identity| identity.is_plain)
}

pub fn arms_only_read_in(config: &Config, folder: &Path) -> bool {
    why_only_reads(config, folder).is_some()
}

pub fn arms_of_the_session_only_read_in(
    daemon: &Daemon,
    session: &SessionId,
    folder: &Path,
) -> bool {
    match daemon.session_file(session) {
        Ok(file) => why_the_session_only_reads(daemon.config(), &file, folder).is_some(),
        Err(_) => arms_only_read_in(daemon.config(), folder),
    }
}

fn why_the_session_only_reads(
    config: &Config,
    file: &SessionFile,
    folder: &Path,
) -> Option<WhyOnlyReads> {
    let is_its_scratch_folder = scratch::own_folder(&config.home, file)
        .is_some_and(|own| own == folder && scratch::is_in_place(&config.home, folder));
    if is_its_scratch_folder {
        None
    } else {
        why_only_reads(config, folder)
    }
}

fn why_only_reads(config: &Config, folder: &Path) -> Option<WhyOnlyReads> {
    let folder = real(folder);
    let is_big = |home: &Path| {
        let home = real(home);
        let mut inside = BIG_FOLDERS_IN_HOME.iter().map(|name| home.join(name));
        folder == home || inside.any(|big| folder == real(&big))
    };
    let user_home = config.agent_env.user_home.as_deref();
    if folder.parent().is_none() || user_home.is_some_and(is_big) {
        return Some(WhyOnlyReads::BigFolder);
    }
    let home = real(&config.home);
    (folder.starts_with(&home) || home.starts_with(&folder)).then_some(WhyOnlyReads::HoldsTako)
}

fn real(folder: &Path) -> PathBuf {
    fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf())
}

pub fn fit(file: &mut SessionFile, plain: &[PlainFolder], your_default: PermissionMode) {
    let only_reads = plain.iter().find_map(PlainFolder::only_reads);
    let held_too_much = file.only_reads.take_if(|only_reads| {
        only_reads.why == WhyOnlyReads::HoldsTooMuch
            && plain.iter().any(|plain| plain.folder == only_reads.folder)
    });
    let was_locked = file.only_reads.take().is_some();
    if let Some(only_reads) = only_reads.or(held_too_much) {
        file.only_read(only_reads);
        return;
    }
    let has_your_default = !file.picked_mode && file.mode == your_default;
    if was_locked || has_your_default {
        file.mode = start_mode(plain, your_default);
    }
}

fn start_mode(plain: &[PlainFolder], your_default: PermissionMode) -> PermissionMode {
    let has_one_of_yours = plain.iter().any(|plain| !plain.is_scratch);
    if has_one_of_yours {
        your_default.min(PermissionMode::Ask)
    } else {
        your_default
    }
}

impl PlainFolder {
    fn only_reads(&self) -> Option<OnlyReads> {
        Some(OnlyReads {
            folder: self.folder.clone(),
            why: self.only_reads?,
        })
    }
}

impl SessionFile {
    fn only_read(&mut self, only_reads: OnlyReads) {
        self.mode = PermissionMode::ReadOnly;
        self.only_reads = Some(only_reads);
    }
}

pub fn holds_too_much(daemon: &Arc<Daemon>, session: &SessionId, folder: &Path) {
    let is_known = daemon
        .session_file(session)
        .is_ok_and(|file| file.only_reads.is_some());
    if is_known {
        return;
    }
    let only_reads = OnlyReads {
        folder: folder.to_path_buf(),
        why: WhyOnlyReads::HoldsTooMuch,
    };
    daemon.change_session(session, |file| file.only_read(only_reads));
    mode_methods::tell_arms_later(daemon, session, PermissionMode::ReadOnly);
}

fn fits_again(daemon: &Arc<Daemon>, session: &SessionId, folder: &Path, plain: &[PlainFolder]) {
    let held_too_much = daemon.session_file(session).is_ok_and(|file| {
        file.only_reads.is_some_and(|only_reads| {
            only_reads.why == WhyOnlyReads::HoldsTooMuch && only_reads.folder == folder
        })
    });
    if !held_too_much {
        return;
    }
    let mode = start_mode(plain, mode_methods::default_mode(daemon));
    daemon.change_session(session, |file| {
        file.only_reads = None;
        file.mode = mode;
    });
    mode_methods::tell_arms_later(daemon, session, mode);
}

pub async fn save_copies(daemon: &Arc<Daemon>, session: &SessionId) {
    let Ok(file) = daemon.session_file(session) else {
        return;
    };
    let git = daemon.git().await;
    let (saving, saved) = (Arc::clone(daemon), session.clone());
    let done = tokio::task::spawn_blocking(move || {
        let home = &saving.config().home;
        let all = among(saving.config(), &file);
        for plain in all.iter().filter(|plain| plain.only_reads.is_none()) {
            let copies = saving.copies().of(&git, home, &saved, &plain.folder);
            match copies
                .map_err(CantSave::from)
                .and_then(|copies| copies.save())
            {
                Ok(save) => {
                    first_write::start_again_after(&saving, &saved, &plain.folder, &save);
                    fits_again(&saving, &saved, &plain.folder, &all);
                }
                Err(CantSave::HoldsTooMuch) => holds_too_much(&saving, &saved, &plain.folder),
                Err(CantSave::Failed(error)) => {
                    tracing::warn!(%error, "can't save the first copy of a folder");
                }
            }
        }
    });
    if let Err(error) = done.await {
        tracing::warn!(%error, "can't save the copies of a session");
    }
}

#[cfg(test)]
mod tests;
