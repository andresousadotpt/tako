use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::{FileError, KeyPath, RepoId};

use crate::daemon::Daemon;
use crate::definitions::DefinitionFile;
use crate::trust::files::TAKO_FOLDER;
use crate::{repo_methods, repo_settings, trust_methods};

const ON: &str = "on";

pub trait StartsOff: Sized + Send + 'static {
    const FOLDER: &'static str;

    fn in_a_repo(daemon: &Daemon, repo: &Path, own: RepoOrFolder) -> Vec<DefinitionFile<Self>>;
}

#[derive(Debug)]
pub struct InARepo<T> {
    pub repo: RepoId,
    pub folder: PathBuf,
    pub name: String,
    pub path: PathBuf,
    pub read: Result<T, FileError>,
    pub on: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ToReview {
    pub repo: RepoId,
    pub folder: PathBuf,
    pub count: usize,
}

#[derive(Debug)]
pub struct InRepos<T> {
    pub files: Vec<InARepo<T>>,
    pub to_review: Vec<ToReview>,
}

struct RepoWithFiles {
    repo: RepoId,
    newest: Option<PathBuf>,
    on: BTreeMap<String, PathBuf>,
}

impl<T> Default for InRepos<T> {
    fn default() -> InRepos<T> {
        InRepos {
            files: Vec::new(),
            to_review: Vec::new(),
        }
    }
}

pub fn on_key<T: StartsOff>(name: &str) -> KeyPath {
    vec![ON.to_string(), T::FOLDER.to_string(), name.to_string()]
}

pub async fn in_repos<T: StartsOff>(
    daemon: &Arc<Daemon>,
    started_before: Vec<RepoId>,
) -> InRepos<T> {
    let listing = Arc::clone(daemon);
    let listed =
        tokio::task::spawn_blocking(move || repos_with_files::<T>(&listing, started_before)).await;
    let Ok(repos) = listed else {
        return InRepos::default();
    };
    let folders: Vec<PathBuf> = repos
        .iter()
        .flat_map(|repo| repo.newest.iter().chain(repo.on.values()))
        .cloned()
        .collect();
    trust_methods::check_folders_never_checked(daemon, &folders).await;
    let reading = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || {
        let mut all = InRepos::default();
        for repo in repos {
            all.add(&reading, &repo);
        }
        all
    })
    .await
    .unwrap_or_default()
}

fn repos_with_files<T: StartsOff>(
    daemon: &Daemon,
    started_before: Vec<RepoId>,
) -> Vec<RepoWithFiles> {
    let listed = daemon.list_repos();
    let home = &daemon.config().home;
    let mut repos: Vec<RepoId> = repo_methods::yours(daemon)
        .into_iter()
        .map(|listed| listed.repo)
        .collect();
    for repo in started_before {
        if !repos.contains(&repo) {
            repos.push(repo);
        }
    }
    let with_files = repos.into_iter().map(|repo| RepoWithFiles {
        newest: repo_methods::newest_folder_in(&listed, &repo)
            .filter(|folder| has_any::<T>(folder)),
        on: turned_on::<T>(home, &repo),
        repo,
    });
    with_files
        .filter(|repo| repo.newest.is_some() || !repo.on.is_empty())
        .collect()
}

fn has_any<T: StartsOff>(folder: &Path) -> bool {
    folder.join(TAKO_FOLDER).join(T::FOLDER).is_dir()
}

fn turned_on<T: StartsOff>(home: &Path, repo: &RepoId) -> BTreeMap<String, PathBuf> {
    let Ok((_, values)) = repo_settings::read(home, repo) else {
        return BTreeMap::new();
    };
    let Value::Object(on) = &values[ON][T::FOLDER] else {
        return BTreeMap::new();
    };
    on.iter()
        .filter_map(|(name, folder)| Some((name.clone(), PathBuf::from(folder.as_str()?))))
        .filter(|(_, folder)| has_any::<T>(folder))
        .collect()
}

impl<T: StartsOff> InRepos<T> {
    fn add(&mut self, daemon: &Daemon, with_files: &RepoWithFiles) {
        let repo = &with_files.repo;
        let in_folder = |folder: &Path| {
            let own = daemon.trust().repo_or_folder(folder);
            T::in_a_repo(daemon, folder, own)
        };
        let found = |file: DefinitionFile<T>, folder: &Path, on: bool| InARepo {
            repo: repo.clone(),
            folder: folder.to_path_buf(),
            name: file.name,
            path: file.path,
            read: file.read,
            on,
        };
        let mut files: Vec<InARepo<T>> = Vec::new();
        for (name, folder) in &with_files.on {
            if !is_trusted_as(daemon, folder, repo) {
                continue;
            }
            let own = in_folder(folder)
                .into_iter()
                .find(|file| file.name == *name);
            files.extend(own.map(|file| found(file, folder, true)));
        }
        if let Some(folder) = &with_files.newest {
            let newest = in_folder(folder);
            if is_trusted_as(daemon, folder, repo) {
                for file in newest {
                    if !files.iter().any(|one| one.name == file.name) {
                        files.push(found(file, folder, false));
                    }
                }
            } else if !newest.is_empty() {
                self.to_review.push(ToReview {
                    repo: repo.clone(),
                    folder: folder.clone(),
                    count: newest.len(),
                });
            }
        }
        files.sort_by(|one, other| one.name.cmp(&other.name));
        self.files.extend(files);
    }
}

pub fn is_trusted_as(daemon: &Daemon, folder: &Path, repo: &RepoId) -> bool {
    let known = daemon.trust().known(folder);
    daemon.trust().is_trusted(folder)
        && known.is_some_and(|known| known.repo.as_ref() == Some(repo))
}
