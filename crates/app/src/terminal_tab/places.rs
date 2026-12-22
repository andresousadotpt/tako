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
    for arm in &info.arms {
        if places.iter().all(|place| place.folder != arm.worktree) {
            places.push(worktree_of(arm));
        }
    }
    places
}

pub fn place_of(folder: &Path, info: Option<&SessionInfo>) -> Place {
    let arm = info.and_then(|info| info.arms.iter().find(|arm| arm.worktree == folder));
    match (arm, info) {
        (Some(arm), _) => worktree_of(arm),
        (None, Some(info)) => session_folder(folder, info),
        (None, None) => folder_alone(folder),
    }
}

fn worktree_of(arm: &SessionArm) -> Place {
    Place {
        folder: arm.worktree.clone(),
        badge: arm.repo.0.clone(),
        name: arm.arm.to_string(),
        detail: arm.branch.clone(),
    }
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
