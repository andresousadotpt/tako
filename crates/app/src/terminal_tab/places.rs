use std::env;
use std::path::{Path, PathBuf};

use tako_protocol::session::{SessionArm, SessionInfo};

use crate::labels;
use crate::sessions::folder_name;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub folder: PathBuf,
    pub badge: String,
    pub name: String,
    pub detail: String,
}

pub fn session_folders(info: &SessionInfo) -> Vec<Place> {
    info.folders
        .iter()
        .map(|folder| session_folder(folder, info))
        .collect()
}

pub fn worktrees(info: &SessionInfo) -> Vec<Place> {
    let mut places: Vec<Place> = Vec::new();
    for worktree in info.arms.iter().filter_map(worktree_of) {
        if places.iter().all(|place| place.folder != worktree.folder) {
            places.push(worktree);
        }
    }
    places
}

pub fn place_of(folder: &Path, info: Option<&SessionInfo>) -> Place {
    let arm = info.and_then(|info| info.arms.iter().find(|arm| arm.works_in(folder)));
    match (arm.and_then(worktree_of), info) {
        (Some(worktree), _) => worktree,
        (None, Some(info)) => session_folder(folder, info),
        (None, None) => folder_alone(folder),
    }
}

fn worktree_of(arm: &SessionArm) -> Option<Place> {
    Some(Place {
        folder: arm.worktree.clone()?,
        badge: arm.repo.0.clone(),
        name: arm.arm.to_string(),
        detail: arm.branch.clone().unwrap_or_default(),
    })
}

fn session_folder(folder: &Path, info: &SessionInfo) -> Place {
    let repo = info.repos.iter().find(|entry| entry.folder == folder);
    let alone = folder_alone(folder);
    Place {
        badge: repo.map_or(alone.badge, |entry| entry.repo.0.clone()),
        ..alone
    }
}

fn folder_alone(folder: &Path) -> Place {
    Place {
        folder: folder.to_path_buf(),
        badge: folder.display().to_string(),
        name: folder_name(folder),
        detail: labels::home_path(folder, env::home_dir().as_deref()),
    }
}
