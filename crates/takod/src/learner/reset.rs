use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::learner::LearnerChanged;
use tako_protocol::method;

use super::areas::AREAS_FILE;
use super::events::EVENTS_FILE;
use super::logs::Logs;
use super::{LEARNER_FOLDER, Learner, locked};
use crate::daemon::Daemon;
use crate::repos_with::repos_with;
use crate::trust::record::repo_folder;

#[derive(Debug)]
pub struct CantDelete {
    pub folder: PathBuf,
    pub error: io::Error,
}

impl Learner {
    fn reset(&self) -> Result<(), CantDelete> {
        let _no_numbers_now = locked(&self.writing);
        let mut logs = self.logs();
        let files = [EVENTS_FILE, AREAS_FILE].into_iter();
        let deleted: Vec<Result<(), CantDelete>> = files
            .flat_map(|file| {
                let repos = repos_with(file, &self.home).into_iter();
                repos.map(move |repo| (repo, file))
            })
            .map(|(repo, file)| {
                let folder = repo_folder(&self.home, &repo);
                delete(&folder, &folder.join(file))
            })
            .chain([delete_your_folder(&self.home.join(LEARNER_FOLDER))])
            .collect();
        *logs = Logs::read(&self.home);
        deleted.into_iter().collect()
    }
}

fn delete(folder: &Path, file: &Path) -> Result<(), CantDelete> {
    gone(folder, fs::remove_file(file))
}

fn delete_your_folder(folder: &Path) -> Result<(), CantDelete> {
    gone(folder, fs::remove_dir_all(folder))
}

fn gone(folder: &Path, deleted: io::Result<()>) -> Result<(), CantDelete> {
    match deleted {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(CantDelete {
            folder: folder.to_path_buf(),
            error,
        }),
        _ => Ok(()),
    }
}

pub fn reset(daemon: &Arc<Daemon>) -> Result<(), CantDelete> {
    let reset = daemon.learner().reset();
    daemon.notify_apps(method::LEARNER_CHANGED, LearnerChanged::default());
    reset
}
