use std::cmp::Reverse;
use std::env;
use std::path::{Path, PathBuf};

use gpui::{App, SharedString};
use tako_protocol::storage::RepoId;

use crate::connection::Connection;
use crate::labels::home_path;
use crate::parts::pick_menu::PickRow;
use crate::parts::repo_badge::name_of_repo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoPlace {
    pub repo: RepoId,
    pub folder: PathBuf,
}

impl RepoPlace {
    pub fn row(&self, is_on: bool, cx: &App) -> PickRow {
        PickRow {
            badge: Some(self.repo.clone()),
            label: name_of_repo(&self.repo, cx).into(),
            right: SharedString::default(),
            is_on,
        }
    }
}

pub fn last_used_first(connection: &Connection) -> Vec<RepoPlace> {
    let last_used = &connection.known_folders().last_used;
    let used = |folder: &PathBuf| Reverse(last_used.get(folder).copied());
    let places = connection.repos().iter().filter_map(|listed| {
        let folder = listed.folders.iter().min_by_key(|folder| used(folder))?;
        Some(RepoPlace {
            repo: listed.repo.clone(),
            folder: folder.clone(),
        })
    });
    let mut places: Vec<RepoPlace> = places.collect();
    places.sort_by_key(|place| used(&place.folder));
    places
}

pub fn repo_written_as(folder: &str, connection: &Connection) -> Option<RepoId> {
    let home = env::home_dir();
    let is_it =
        |known: &PathBuf| known == Path::new(folder) || home_path(known, home.as_deref()) == folder;
    let mut repos = connection.repos().iter();
    let found = repos.find(|listed| listed.folders.iter().any(is_it))?;
    Some(found.repo.clone())
}
