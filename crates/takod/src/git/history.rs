use std::path::Path;

use super::fields::{Fields, unreadable};
use super::{Git, GitError};

const FORMAT: &str = "--format=%h%x00%as%x00%aN%x00%s";
const FIELDS: usize = 4;
const MOST_READ: &str = "--max-count=1000";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastCommit {
    pub id: String,
    pub date: String,
    pub author: String,
    pub title: String,
}

pub fn of(git: &Git, folder: &Path, path: &str) -> Result<Vec<PastCommit>, GitError> {
    let args = [
        "--literal-pathspecs",
        "log",
        "--no-show-signature",
        "-z",
        FORMAT,
        MOST_READ,
        "--",
        path,
    ];
    let printed = git.with_no_network().read(folder, &args)?;
    let fields: Vec<String> = Fields::new(&printed).collect();
    let commits = fields.chunks(FIELDS).map(|commit| match commit {
        [id, date, author, title] => Ok(PastCommit {
            id: id.clone(),
            date: date.clone(),
            author: author.clone(),
            title: title.clone(),
        }),
        _ => Err(unreadable(&args)),
    });
    commits.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    fn titles(repo: &TestRepo, path: &str) -> Vec<String> {
        let commits = of(&test_repo::git(), repo.path(), path).unwrap();
        commits.into_iter().map(|commit| commit.title).collect()
    }

    #[test]
    fn lists_the_commits_of_one_path_with_the_newest_first() {
        let repo = TestRepo::with_a_commit();
        repo.write("src/retry.rs", "one");
        repo.commit("Add the retry");
        repo.write("src/retry.rs", "two");
        repo.commit("Wait longer each time");
        assert_eq!(
            titles(&repo, "src"),
            ["Wait longer each time", "Add the retry"]
        );
        assert_eq!(titles(&repo, ".").len(), 3);
        let newest = of(&test_repo::git(), repo.path(), "src").unwrap().remove(0);
        assert_eq!(newest.author, "Example");
        assert_eq!(newest.date.len(), "2026-12-27".len());
    }

    #[test]
    fn a_path_is_never_an_option_or_a_pattern() {
        let repo = TestRepo::with_a_commit();
        assert!(titles(&repo, "--all").is_empty());
        assert!(titles(&repo, "*.md").is_empty());
    }

    #[test]
    fn a_repo_with_no_commit_is_an_error() {
        let repo = TestRepo::new();
        assert!(of(&test_repo::git(), repo.path(), ".").is_err());
    }
}
