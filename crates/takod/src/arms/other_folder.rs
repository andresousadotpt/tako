use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OtherFolder {
    Repo(PathBuf),
    Plain(PathBuf),
}

impl OtherFolder {
    pub fn path(&self) -> &Path {
        match self {
            OtherFolder::Repo(folder) | OtherFolder::Plain(folder) => folder,
        }
    }

    pub fn plain(&self) -> Option<&Path> {
        match self {
            OtherFolder::Repo(_) => None,
            OtherFolder::Plain(folder) => Some(folder),
        }
    }
}
