use std::path::{Path, PathBuf};

use tako_protocol::storage::RepoId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OtherFolder {
    Repo(PathBuf),
    Plain(PathBuf),
}

impl OtherFolder {
    pub fn new(folder: PathBuf, repo: Option<&RepoId>) -> OtherFolder {
        if repo.is_some_and(RepoId::is_a_folder) {
            OtherFolder::Plain(folder)
        } else {
            OtherFolder::Repo(folder)
        }
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_folder_with_no_repo_is_plain() {
        let folder = PathBuf::from("/course");
        let other = |repo: Option<&str>| {
            let repo = repo.map(|repo| RepoId(repo.to_string()));
            OtherFolder::new(folder.clone(), repo.as_ref())
        };
        let plain = other(Some("folder/9f2c1e0"));
        assert_eq!(plain, OtherFolder::Plain(folder.clone()));
        assert_eq!(plain.plain(), Some(folder.as_path()));
        for repo in [Some("github.com/acme/api"), Some("local/1a2b3c4"), None] {
            assert_eq!(other(repo), OtherFolder::Repo(folder.clone()));
            assert_eq!(other(repo).path(), folder);
            assert_eq!(other(repo).plain(), None);
        }
    }
}
