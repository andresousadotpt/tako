use crate::storage::RepoId;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RepoOrFolder {
    #[default]
    Repo,
    Folder,
}

impl RepoOrFolder {
    pub fn with(has_repo: bool) -> RepoOrFolder {
        if has_repo {
            RepoOrFolder::Repo
        } else {
            RepoOrFolder::Folder
        }
    }

    pub fn of(repo: Option<&RepoId>) -> RepoOrFolder {
        RepoOrFolder::with(repo.is_some_and(|repo| !repo.is_a_folder()))
    }

    pub fn word(self) -> &'static str {
        match self {
            RepoOrFolder::Repo => "repo",
            RepoOrFolder::Folder => "folder",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_id_is_a_folder_and_not_a_repo() {
        let word = |id: &str| RepoOrFolder::of(Some(&RepoId(id.to_string()))).word();
        assert_eq!(word("local/9f2c"), "repo");
        assert_eq!(word("folder/9f2c"), "folder");
        assert_eq!(RepoOrFolder::of(None).word(), "folder");
    }
}
