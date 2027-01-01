use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::schedule::{ScheduleId, SchedulesToReview};
use tako_protocol::storage::{FileError, RepoId};

use crate::cron::Cron;
use crate::daemon::Daemon;
use crate::definitions::schedule::{self, SCHEDULES, Schedule};
use crate::definitions::{DefinitionFile, your_files};
use crate::switches::{self, InARepo, StartsOff, ToReview};
use crate::timer::Watched;

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub id: ScheduleId,
    pub path: PathBuf,
    pub read: Result<Schedule, FileError>,
    pub folder: PathBuf,
    pub on: bool,
}

#[derive(Debug, Default)]
pub struct AllFound {
    pub schedules: Vec<Found>,
    pub to_review: Vec<SchedulesToReview>,
}

impl StartsOff for Schedule {
    const FOLDER: &'static str = SCHEDULES.folder;

    fn in_a_repo(_: &Daemon, repo: &Path, own: RepoOrFolder) -> Vec<DefinitionFile<Schedule>> {
        schedule::in_a_repo(repo, own)
    }
}

impl Found {
    pub fn runs_at(&self) -> Option<&Cron> {
        let read = self.read.as_ref().ok().filter(|_| self.on)?;
        Some(&read.cron)
    }
}

impl From<InARepo<Schedule>> for Found {
    fn from(file: InARepo<Schedule>) -> Found {
        Found {
            id: ScheduleId {
                repo: Some(file.repo),
                name: file.name,
            },
            path: file.path,
            read: file.read,
            folder: file.folder,
            on: file.on,
        }
    }
}

pub fn watched(schedules: &[Found]) -> Vec<Watched> {
    schedules
        .iter()
        .map(|found| Watched {
            key: key_of(&found.id),
            runs_at: found.runs_at().cloned(),
        })
        .collect()
}

pub fn key_of(schedule: &ScheduleId) -> String {
    match &schedule.repo {
        Some(repo) => format!("{}/{}", repo.0, schedule.name),
        None => schedule.name.clone(),
    }
}

fn repo_of(key: &str) -> Option<RepoId> {
    let (repo, _) = key.rsplit_once('/')?;
    Some(RepoId(repo.to_string()))
}

pub async fn one(daemon: &Arc<Daemon>, schedule: &ScheduleId) -> Option<Found> {
    let mut all = all(daemon).await.schedules.into_iter();
    all.find(|found| found.id == *schedule)
}

pub async fn all(daemon: &Arc<Daemon>) -> AllFound {
    let keys = daemon.schedules().timer().keys();
    let started_before = keys.iter().filter_map(|key| repo_of(key)).collect();
    let in_repos = switches::in_repos(daemon, started_before).await;
    let reading = Arc::clone(daemon);
    let yours = tokio::task::spawn_blocking(move || yours(&reading)).await;
    let mut schedules = yours.unwrap_or_default();
    schedules.extend(in_repos.files.into_iter().map(Found::from));
    let to_review = in_repos.to_review.into_iter();
    AllFound {
        schedules,
        to_review: to_review
            .map(
                |ToReview {
                     repo,
                     folder,
                     count,
                 }| SchedulesToReview {
                    repo,
                    folder,
                    count,
                },
            )
            .collect(),
    }
}

fn yours(daemon: &Daemon) -> Vec<Found> {
    let user_home = daemon.config().user_home().unwrap_or_default();
    your_files(&daemon.config().home, &SCHEDULES)
        .into_iter()
        .map(|file| {
            let id = ScheduleId {
                repo: None,
                name: file.name,
            };
            Found {
                folder: match &file.read {
                    Ok(read) => schedule::folder_of(read, &user_home),
                    Err(_) => user_home.clone(),
                },
                on: !daemon.schedules().timer().is_off(&key_of(&id)),
                path: file.path,
                read: file.read,
                id,
            }
        })
        .collect()
}
