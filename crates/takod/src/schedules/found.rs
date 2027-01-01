use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::schedule::{ScheduleId, SchedulesToReview};
use tako_protocol::storage::{FileError, KeyPath, RepoId};

use crate::cron::Cron;
use crate::daemon::Daemon;
use crate::definitions::schedule::{self, SCHEDULES, Schedule};
use crate::definitions::{DefinitionFile, repo_folder, your_files};
use crate::timer::Watched;
use crate::{repo_methods, repo_settings, trust_methods};

const ON: &str = "on";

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

struct RepoSchedules {
    repo: RepoId,
    newest: Option<PathBuf>,
    on: BTreeMap<String, PathBuf>,
}

impl Found {
    pub fn runs_at(&self) -> Option<&Cron> {
        let read = self.read.as_ref().ok().filter(|_| self.on)?;
        Some(&read.cron)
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

pub fn on_key(name: &str) -> KeyPath {
    vec![
        ON.to_string(),
        SCHEDULES.folder.to_string(),
        name.to_string(),
    ]
}

pub async fn one(daemon: &Arc<Daemon>, schedule: &ScheduleId) -> Option<Found> {
    let mut all = all(daemon).await.schedules.into_iter();
    all.find(|found| found.id == *schedule)
}

pub async fn all(daemon: &Arc<Daemon>) -> AllFound {
    let listing = Arc::clone(daemon);
    let Ok(repos) = tokio::task::spawn_blocking(move || repos_with_schedules(&listing)).await
    else {
        return AllFound::default();
    };
    let folders: Vec<PathBuf> = repos
        .iter()
        .flat_map(|repo| repo.newest.iter().chain(repo.on.values()))
        .cloned()
        .collect();
    trust_methods::check_folders_never_checked(daemon, &folders).await;
    let reading = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || read_all(&reading, repos))
        .await
        .unwrap_or_default()
}

fn repos_with_schedules(daemon: &Daemon) -> Vec<RepoSchedules> {
    let listed = daemon.list_repos();
    let home = &daemon.config().home;
    let mut repos: Vec<RepoId> = repo_methods::yours(daemon)
        .into_iter()
        .map(|listed| listed.repo)
        .collect();
    for repo in daemon
        .schedules()
        .timer()
        .keys()
        .iter()
        .filter_map(|key| repo_of(key))
    {
        if !repos.contains(&repo) {
            repos.push(repo);
        }
    }
    let with_schedules = repos.into_iter().map(|repo| RepoSchedules {
        newest: repo_methods::newest_folder_in(&listed, &repo).filter(|folder| has_any(folder)),
        on: turned_on(home, &repo),
        repo,
    });
    with_schedules
        .filter(|repo| repo.newest.is_some() || !repo.on.is_empty())
        .collect()
}

fn repo_of(key: &str) -> Option<RepoId> {
    let (repo, _) = key.rsplit_once('/')?;
    Some(RepoId(repo.to_string()))
}

fn has_any(folder: &Path) -> bool {
    repo_folder(folder, &SCHEDULES).is_dir()
}

fn turned_on(home: &Path, repo: &RepoId) -> BTreeMap<String, PathBuf> {
    let Ok((_, values)) = repo_settings::read(home, repo) else {
        return BTreeMap::new();
    };
    let Value::Object(on) = &values[ON][SCHEDULES.folder] else {
        return BTreeMap::new();
    };
    on.iter()
        .filter_map(|(name, folder)| Some((name.clone(), PathBuf::from(folder.as_str()?))))
        .filter(|(_, folder)| has_any(folder))
        .collect()
}

fn read_all(daemon: &Daemon, repos: Vec<RepoSchedules>) -> AllFound {
    let mut all = AllFound {
        schedules: yours(daemon),
        to_review: Vec::new(),
    };
    for repo in repos {
        all.add_repo(daemon, &repo);
    }
    all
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

impl AllFound {
    fn add_repo(&mut self, daemon: &Daemon, repo: &RepoSchedules) {
        let in_folder = |folder: &Path| {
            let own = daemon.trust().repo_or_folder(folder);
            schedule::in_a_repo(folder, own)
        };
        let found = |file: DefinitionFile<Schedule>, folder: &Path, on: bool| Found {
            id: ScheduleId {
                repo: Some(repo.repo.clone()),
                name: file.name,
            },
            path: file.path,
            read: file.read,
            folder: folder.to_path_buf(),
            on,
        };
        let mut schedules = Vec::new();
        for (name, folder) in &repo.on {
            if !is_trusted_as(daemon, folder, &repo.repo) {
                continue;
            }
            let own = in_folder(folder)
                .into_iter()
                .find(|file| file.name == *name);
            schedules.extend(own.map(|file| found(file, folder, true)));
        }
        if let Some(folder) = &repo.newest {
            let files = in_folder(folder);
            if is_trusted_as(daemon, folder, &repo.repo) {
                for file in files {
                    let is_listed = schedules.iter().any(|one: &Found| one.id.name == file.name);
                    if !is_listed {
                        schedules.push(found(file, folder, false));
                    }
                }
            } else if !files.is_empty() {
                self.to_review.push(SchedulesToReview {
                    repo: repo.repo.clone(),
                    folder: folder.clone(),
                    count: files.len(),
                });
            }
        }
        schedules.sort_by(|one, other| one.id.name.cmp(&other.id.name));
        self.schedules.extend(schedules);
    }
}

pub fn is_trusted_as(daemon: &Daemon, folder: &Path, repo: &RepoId) -> bool {
    let known = daemon.trust().known(folder);
    daemon.trust().is_trusted(folder)
        && known.is_some_and(|known| known.repo.as_ref() == Some(repo))
}
