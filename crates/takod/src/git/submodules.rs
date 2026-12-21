use std::path::Path;

use super::fields::Fields;
use super::{Git, GitError};

const ARGS: [&str; 3] = ["ls-files", "--stage", "-z"];
const SUBMODULE: &str = "160000 ";

pub fn checked_out(git: &Git, worktree: &Path) -> Result<Vec<String>, GitError> {
    let printed = git.read(worktree, &ARGS)?;
    Ok(Fields::new(&printed)
        .filter(|line| line.starts_with(SUBMODULE))
        .filter_map(|line| line.split_once('\t').map(|(_, path)| path.to_string()))
        .filter(|path| worktree.join(path).join(".git").exists())
        .collect())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    #[test]
    fn lists_only_the_submodules_on_disk() {
        let repo = TestRepo::with_a_submodule("libs/net");
        let git = test_repo::git();
        assert_eq!(checked_out(&git, repo.path()).unwrap(), ["libs/net"]);
        fs::remove_dir_all(repo.path().join("libs/net")).unwrap();
        assert!(checked_out(&git, repo.path()).unwrap().is_empty());
    }
}
