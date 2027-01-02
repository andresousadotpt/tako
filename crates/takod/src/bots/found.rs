use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::bot::{BotId, BotsToReview};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::FileError;

use crate::daemon::Daemon;
use crate::definitions::DefinitionFile;
use crate::definitions::bot::{self, BOTS, Bot};
use crate::switches::{self, InARepo, StartsOff, ToReview};
use crate::timer::{Kind, key_of, repo_of};

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub id: BotId,
    pub path: PathBuf,
    pub folder: Option<PathBuf>,
    pub read: Result<Bot, FileError>,
    pub on: bool,
}

#[derive(Debug, Default)]
pub struct AllFound {
    pub bots: Vec<Found>,
    pub to_review: Vec<BotsToReview>,
}

impl Found {
    pub fn turn(&self, daemon: &Daemon, on: bool) -> Result<(), RpcError> {
        let BotId { repo, name } = &self.id;
        let Some(repo) = repo else {
            return switches::turn_yours(daemon, Kind::Bots, name, on);
        };
        let folder = self.folder.as_deref().filter(|_| on);
        switches::turn_in_a_repo::<Bot>(daemon, repo, name, folder)?;
        daemon.timer().starts_over(&key_of(Some(repo), name));
        Ok(())
    }
}

impl StartsOff for Bot {
    const FOLDER: &'static str = BOTS.folder;

    fn in_a_repo(daemon: &Daemon, repo: &Path, own: RepoOrFolder) -> Vec<DefinitionFile<Bot>> {
        bot::in_a_repo(&daemon.config().home, repo, own)
    }
}

impl From<InARepo<Bot>> for Found {
    fn from(file: InARepo<Bot>) -> Found {
        Found {
            id: BotId {
                repo: Some(file.repo),
                name: file.name,
            },
            path: file.path,
            folder: Some(file.folder),
            read: file.read,
            on: file.on,
        }
    }
}

pub async fn one(daemon: &Arc<Daemon>, id: &BotId) -> Result<Found, RpcError> {
    let mut bots = all(daemon).await.bots.into_iter();
    bots.find(|found| found.id == *id)
        .ok_or_else(|| RpcError::not_found("bot", &id.name))
}

pub async fn all(daemon: &Arc<Daemon>) -> AllFound {
    let keys = daemon.timer().keys(Kind::Bots);
    let started_before = keys.iter().filter_map(|key| repo_of(key)).collect();
    let in_repos = switches::in_repos(daemon, started_before).await;
    let reading = Arc::clone(daemon);
    let yours = tokio::task::spawn_blocking(move || yours(&reading)).await;
    let mut bots = yours.unwrap_or_default();
    bots.extend(in_repos.files.into_iter().map(Found::from));
    let to_review = in_repos.to_review.into_iter();
    AllFound {
        bots,
        to_review: to_review
            .map(
                |ToReview {
                     repo,
                     folder,
                     count,
                 }| BotsToReview {
                    repo,
                    folder,
                    count,
                },
            )
            .collect(),
    }
}

fn yours(daemon: &Daemon) -> Vec<Found> {
    let files = bot::yours(&daemon.config().home).into_iter();
    files
        .map(|file| Found {
            on: !daemon.timer().is_off(Kind::Bots, &key_of(None, &file.name)),
            id: BotId {
                repo: None,
                name: file.name,
            },
            path: file.path,
            folder: None,
            read: file.read,
        })
        .collect()
}
