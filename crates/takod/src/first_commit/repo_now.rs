use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::CantMake;
use crate::folder_id::has_a_commit;
use crate::git::{Git, GitError};

const GIT_FOLDER: &str = ".git";
const NEVER_A_LINK: [&str; 6] = ["HEAD", "config", "index", "objects", "objects/pack", "refs"];
const ELSEWHERE: &str = "commondir";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoNow {
    NoRepo,
    NoCommit { git_folder: PathBuf },
    HasACommit,
    InsideARepo(PathBuf),
    LinksInGit,
}

impl RepoNow {
    pub fn of(git: &Git, folder: &Path) -> Result<RepoNow, GitError> {
        let git_folder = folder.join(GIT_FOLDER);
        let found = match fs::symlink_metadata(&git_folder) {
            Ok(found) => found,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(match repo_above(folder) {
                    Some(repo) => RepoNow::InsideARepo(repo),
                    None => RepoNow::NoRepo,
                });
            }
            Err(error) => return Err(GitError::Files(error)),
        };
        if !found.is_dir() || leads_elsewhere(&git_folder) {
            return Ok(RepoNow::LinksInGit);
        }
        Ok(if has_a_commit(git, folder)? {
            RepoNow::HasACommit
        } else {
            RepoNow::NoCommit { git_folder }
        })
    }

    pub fn can_get_a_first_commit(&self) -> bool {
        matches!(self, RepoNow::NoRepo | RepoNow::NoCommit { .. })
    }

    pub fn git_folder(&self) -> Result<Option<&Path>, CantMake> {
        match self {
            RepoNow::NoRepo => Ok(None),
            RepoNow::NoCommit { git_folder } => Ok(Some(git_folder)),
            RepoNow::HasACommit => Err(CantMake::AlreadyARepo),
            RepoNow::InsideARepo(repo) => Err(CantMake::InsideARepo(repo.clone())),
            RepoNow::LinksInGit => Err(CantMake::LinksInGit),
        }
    }
}

fn repo_above(folder: &Path) -> Option<PathBuf> {
    folder
        .ancestors()
        .skip(1)
        .find(|above| above.join(GIT_FOLDER).symlink_metadata().is_ok())
        .map(Path::to_path_buf)
}

fn leads_elsewhere(git_folder: &Path) -> bool {
    let is_a_link = |name: &&str| {
        let found = fs::symlink_metadata(git_folder.join(name));
        found.is_ok_and(|found| found.is_symlink())
    };
    NEVER_A_LINK.iter().any(is_a_link) || git_folder.join(ELSEWHERE).symlink_metadata().is_ok()
}
