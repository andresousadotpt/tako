use std::fs;
use std::path::{Path, PathBuf};

use tako_protocol::session::KeptBranch;
use tako_protocol::storage::RepoId;

use super::BRANCH_PREFIX;
use crate::git::{CHECKOUT_LIMIT, Git, GitError, LOCAL_LIMIT};

const COMMITS_ON_NO_BRANCH: [&str; 7] = [
    "rev-list",
    "--count",
    "HEAD",
    "--not",
    "--branches",
    "--tags",
    "--remotes",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub worktrees: PathBuf,
    pub worktree: PathBuf,
    pub folder: PathBuf,
    pub repo: RepoId,
    pub branch: String,
    pub base: String,
}

pub fn remove(git: &Git, removal: &Removal) -> Result<Vec<KeptBranch>, GitError> {
    if !removal.folder.is_dir() && !removal.worktree.is_dir() {
        return Ok(Vec::new());
    }
    let removal = &with_the_repo_of_the_worktree(git, removal)?;
    let for_detached = format!("{}-detached", removal.branch);
    keep_detached_commits(git, &removal.worktree, &for_detached)?;
    remove_worktree(git, removal)?;
    remove_empty_parents(removal);
    let mut kept = Vec::new();
    for branch in [&removal.branch, &for_detached] {
        kept.extend(delete_if_merged(git, removal, branch)?);
    }
    Ok(kept)
}

fn with_the_repo_of_the_worktree(git: &Git, removal: &Removal) -> Result<Removal, GitError> {
    if !removal.worktree.is_dir() {
        return Ok(removal.clone());
    }
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    Ok(Removal {
        folder: PathBuf::from(git.read_line(&removal.worktree, &args)?),
        ..removal.clone()
    })
}

fn keep_detached_commits(git: &Git, worktree: &Path, branch: &str) -> Result<(), GitError> {
    if !worktree.is_dir() || !has_a_commit(git, worktree)? {
        return Ok(());
    }
    if git.read_line(worktree, &COMMITS_ON_NO_BRANCH)? == "0" {
        return Ok(());
    }
    git.write(worktree, &["branch", branch, "HEAD"], LOCAL_LIMIT)
}

fn has_a_commit(git: &Git, worktree: &Path) -> Result<bool, GitError> {
    let args = ["rev-parse", "--verify", "--quiet", "HEAD"];
    Ok(git.read_lines(worktree, &args)?.is_some())
}

fn remove_worktree(git: &Git, removal: &Removal) -> Result<(), GitError> {
    let path = removal.worktree.to_string_lossy();
    let args = ["worktree", "remove", "--force", "--force", &path];
    match git.write(&removal.folder, &args, CHECKOUT_LIMIT) {
        Err(GitError::Failed { .. }) if !removal.worktree.exists() => Ok(()),
        removed => removed,
    }
}

fn remove_empty_parents(removal: &Removal) {
    let parents = removal.worktree.ancestors().skip(1);
    for parent in parents
        .take_while(|parent| parent.starts_with(&removal.worktrees) && *parent != removal.worktrees)
    {
        if fs::remove_dir(parent).is_err() {
            return;
        }
    }
}

fn delete_if_merged(
    git: &Git,
    removal: &Removal,
    branch: &str,
) -> Result<Option<KeptBranch>, GitError> {
    let reference = format!("refs/heads/{branch}");
    let Some(checked_out_in) = checked_out_in(git, &removal.folder, &reference)? else {
        return Ok(None);
    };
    let commits = commits_not_merged(git, removal, &reference)?;
    if commits > 0 {
        return Ok(Some(KeptBranch {
            repo: removal.repo.clone(),
            branch: branch.to_string(),
            commits,
        }));
    }
    if checked_out_in.is_empty() {
        git.write(
            &removal.folder,
            &["branch", "--quiet", "-D", branch],
            LOCAL_LIMIT,
        )?;
    }
    Ok(None)
}

fn checked_out_in(git: &Git, folder: &Path, reference: &str) -> Result<Option<String>, GitError> {
    let format = "--format=%(refname):%(worktreepath)";
    let listed = git.read_lines(folder, &["for-each-ref", format, reference])?;
    let found = listed.unwrap_or_default().into_iter().find_map(|line| {
        let (name, worktree) = line.split_once(':')?;
        (name == reference).then(|| worktree.to_string())
    });
    Ok(found)
}

fn commits_not_merged(git: &Git, removal: &Removal, reference: &str) -> Result<u32, GitError> {
    let not_yours = format!("--exclude={BRANCH_PREFIX}/*");
    let not_yours_on_a_remote = format!("--exclude=*/{BRANCH_PREFIX}/*");
    let args = [
        "rev-list",
        "--count",
        "--ignore-missing",
        reference,
        "--not",
        &removal.base,
        &not_yours,
        "--branches",
        &not_yours_on_a_remote,
        "--remotes",
    ];
    let count = git.read_line(&removal.folder, &args)?;
    Ok(count.parse().unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use tako_protocol::arm::ArmId;
    use tako_protocol::types::SessionId;

    use super::super::{NewWorktree, WORKTREES, create};
    use super::*;
    use crate::git::test_repo::{self, TestRepo, git_in};

    const BRANCH: &str = "tako/api/fake-1";

    struct Setup {
        home: tempfile::TempDir,
        repo: TestRepo,
        removal: Removal,
    }

    fn setup() -> Setup {
        let home = tempfile::tempdir().unwrap();
        let repo = TestRepo::with_a_commit();
        let id = RepoId("github.com/acme/api".to_string());
        let new = NewWorktree::for_arm(
            home.path(),
            repo.path(),
            &id,
            &SessionId("api".to_string()),
            &ArmId("fake-1".to_string()),
        );
        let created = create(&test_repo::git(), &new).unwrap();
        let removal = Removal {
            worktrees: home.path().join(WORKTREES),
            worktree: created.worktree,
            folder: repo.path().to_path_buf(),
            repo: id,
            branch: created.branch,
            base: created.base,
        };
        Setup {
            home,
            repo,
            removal,
        }
    }

    impl Setup {
        fn commit(&self, name: &str) {
            let worktree = &self.removal.worktree;
            fs::write(worktree.join(name), "new\n").unwrap();
            git_in(worktree, &["add", "--all"]);
            git_in(worktree, &["commit", "-q", "-m", name]);
        }

        fn remove(&self) -> Vec<(String, u32)> {
            remove(&test_repo::git(), &self.removal)
                .unwrap()
                .into_iter()
                .map(|kept| (kept.branch, kept.commits))
                .collect()
        }

        fn branches(&self) -> String {
            self.repo
                .git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])
        }
    }

    #[test]
    fn removes_the_worktree_its_empty_folders_and_the_branch() {
        let setup = setup();
        fs::write(setup.removal.worktree.join("new.txt"), "new\n").unwrap();
        assert_eq!(setup.remove(), []);
        assert!(!setup.home.path().join("worktrees/github.com").exists());
        assert!(setup.home.path().join("worktrees").is_dir());
        assert_eq!(setup.branches(), "main");
        let listed = setup.repo.git(&["worktree", "list", "--porcelain"]);
        assert!(!listed.contains("fake-1"), "{listed}");
    }

    #[test]
    fn keeps_a_branch_with_commits_that_arent_merged() {
        let setup = setup();
        setup.commit("one.txt");
        setup.commit("two.txt");
        setup.repo.git(&["branch", "tako/other/fake-2", BRANCH]);
        setup
            .repo
            .git(&["update-ref", "refs/remotes/origin/tako/api/fake-1", BRANCH]);
        assert_eq!(setup.remove(), [(BRANCH.to_string(), 2)]);
        assert!(setup.branches().contains(BRANCH));
    }

    #[test]
    fn deletes_a_branch_you_merged() {
        let setup = setup();
        setup.commit("one.txt");
        setup.repo.git(&["merge", "-q", "--no-ff", BRANCH]);
        assert_eq!(setup.remove(), []);
        assert_eq!(setup.branches(), "main");
    }

    #[test]
    fn commits_on_no_branch_get_one() {
        let setup = setup();
        git_in(&setup.removal.worktree, &["switch", "-q", "--detach"]);
        setup.commit("one.txt");
        assert_eq!(
            setup.remove(),
            [("tako/api/fake-1-detached".to_string(), 1)]
        );
    }

    #[test]
    fn a_second_removal_gives_the_same_answer() {
        let setup = setup();
        setup.commit("one.txt");
        let first = setup.remove();
        assert_eq!(setup.remove(), first);
    }

    #[test]
    fn a_worktree_folder_that_is_gone_is_no_error() {
        let setup = setup();
        fs::remove_dir_all(&setup.removal.worktree).unwrap();
        assert_eq!(setup.remove(), []);
        assert_eq!(setup.branches(), "main");
    }

    #[test]
    fn finds_the_right_clone_when_two_have_the_same_repo_id() {
        let mut setup = setup();
        let other_clone = TestRepo::with_a_commit();
        setup.removal.folder = other_clone.path().to_path_buf();
        assert_eq!(setup.remove(), []);
        assert_eq!(setup.branches(), "main");
    }

    #[test]
    fn a_repo_that_is_gone_with_its_worktree_leaves_nothing_to_do() {
        let setup = setup();
        fs::remove_dir_all(&setup.removal.worktree).unwrap();
        fs::remove_dir_all(setup.repo.path()).unwrap();
        assert_eq!(setup.remove(), []);
    }
}
