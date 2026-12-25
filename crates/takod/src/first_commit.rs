pub mod repo_now;

mod files;
mod gitignore;
mod make;
mod publish;
mod replaced;

use std::io;
use std::path::PathBuf;

pub use self::files::look;
pub use self::make::{Make, make};
use crate::git::GitError;

#[derive(Debug)]
pub enum CantMake {
    Changed,
    AlreadyARepo,
    InsideARepo(PathBuf),
    LinksInGit,
    HoldsTooMuch,
    NoNameInGit,
    GitignoreIsNoFile,
    GitIsBusy,
    Failed(GitError),
}

impl From<GitError> for CantMake {
    fn from(error: GitError) -> CantMake {
        CantMake::Failed(error)
    }
}

impl From<io::Error> for CantMake {
    fn from(error: io::Error) -> CantMake {
        CantMake::Failed(GitError::Files(error))
    }
}

#[cfg(test)]
mod tests;
