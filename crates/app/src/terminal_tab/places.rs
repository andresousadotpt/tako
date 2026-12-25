use std::env;
use std::path::{Path, PathBuf};

use tako_protocol::session::{SessionArm, SessionInfo};

use crate::labels;
use crate::labels::scratch::SCRATCH_FOLDER;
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
    let repo = info.newest_repo_of(folder);
    let alone = folder_alone(folder);
    let name = if info.is_scratch(folder) {
        SCRATCH_FOLDER.to_string()
    } else {
        alone.name
    };
    Place {
        name,
        badge: repo.map_or(alone.badge, |repo| repo.0.clone()),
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn info(repos: &[&str]) -> SessionInfo {
        let repos: Vec<_> = repos
            .iter()
            .map(|repo| json!({"repo": repo, "folder": "/work/course"}))
            .collect();
        serde_json::from_value(json!({
            "session": "exercises",
            "folders": ["/work/course"],
            "repos": repos,
            "mode": "ask",
            "model": null,
            "arms": [],
        }))
        .unwrap()
    }

    #[test]
    fn a_scratch_folder_goes_by_what_it_is() {
        let mut info = info(&[]);
        assert_eq!(session_folders(&info)[0].name, "course");
        info.scratch = Some(PathBuf::from("/work/course"));
        assert_eq!(session_folders(&info)[0].name, "Scratch folder");
    }

    #[test]
    fn a_plain_folder_that_became_a_repo_has_the_repos_badge() {
        let badge = |info: &SessionInfo| session_folders(info)[0].badge.clone();
        assert_eq!(badge(&info(&["folder/1a2b"])), "folder/1a2b");
        assert_eq!(badge(&info(&["folder/1a2b", "local/9f2c"])), "local/9f2c");
        assert_eq!(badge(&info(&[])), "/work/course");
    }
}
