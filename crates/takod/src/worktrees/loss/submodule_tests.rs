use super::super::remove;
use super::super::test_worktree::{BRANCH, TestWorktree};
use super::*;
use crate::git::test_repo::{TestRepo, git_in};

const NET: &str = "libs/net";
const INNER: &str = "libs/net/deep/inner";

struct Setup {
    worktree: TestWorktree,
    _remotes: [TestRepo; 2],
}

impl Setup {
    fn new() -> Setup {
        let setup = Setup::not_checked_out();
        setup.worktree.check_out_submodules();
        setup
    }

    fn not_checked_out() -> Setup {
        let inner = TestRepo::with_a_commit();
        let net = TestRepo::with_a_commit();
        net.add_submodule(&inner, "deep/inner");
        let repo = TestRepo::with_a_commit();
        repo.add_submodule(&net, NET);
        Setup {
            worktree: TestWorktree::of(repo),
            _remotes: [inner, net],
        }
    }

    fn git(&self, submodule: &str, args: &[&str]) -> String {
        git_in(&self.worktree.path().join(submodule), args)
    }

    fn commit_in(&self, submodule: &str, message: &str) {
        let args = ["commit", "-q", "--allow-empty", "-m", message];
        self.git(submodule, &args);
    }

    fn loss(&self) -> Loss {
        of(&self.worktree.takods_git(), &self.worktree.removal).unwrap()
    }

    fn work(&self) -> UncommittedWorktree {
        match self.loss() {
            Loss::Work(work) => work,
            other => panic!("no work to lose: {other:?}"),
        }
    }

    fn commits(&self) -> Vec<(String, u32)> {
        let listed = self.work().submodules.into_iter();
        listed.map(|found| (found.path, found.commits)).collect()
    }
}

fn one(path: &str, commits: u32) -> Vec<(String, u32)> {
    vec![(path.to_string(), commits)]
}

#[test]
fn a_submodule_you_didnt_change_loses_nothing() {
    assert_eq!(Setup::new().loss(), Loss::Nothing);
    assert_eq!(Setup::not_checked_out().loss(), Loss::Nothing);
}

#[test]
fn commits_in_a_submodule_count_when_everything_is_committed() {
    let setup = Setup::new();
    setup.commit_in(NET, "One");
    setup.commit_in(NET, "Two");
    setup.worktree.commit("Use the new net");
    let work = setup.work();
    assert!(work.files.is_empty() && work.ignored.is_empty());
    assert_eq!(setup.commits(), one(NET, 2));
}

#[test]
fn a_commit_a_remote_branch_has_is_safe() {
    let setup = Setup::new();
    setup.git(NET, &["switch", "-q", "-c", "retry"]);
    setup.commit_in(NET, "Pushed");
    setup.worktree.commit("Use the new net");
    assert_eq!(setup.commits(), one(NET, 1));
    setup.git(NET, &["push", "-q", "origin", "retry"]);
    assert_eq!(setup.loss(), Loss::Nothing);
    setup.commit_in(NET, "Not pushed");
    assert_eq!(setup.commits(), one(NET, 1));
}

#[test]
fn a_nested_submodule_counts() {
    let setup = Setup::new();
    setup.commit_in(INNER, "Deep");
    assert_eq!(setup.commits(), one(INNER, 1));
    git_in(
        &setup.worktree.path().join(NET),
        &["commit", "-q", "-a", "-m", "Use the new inner"],
    );
    assert_eq!(
        setup.commits(),
        [(NET.to_string(), 1), (INNER.to_string(), 1)]
    );
}

#[test]
fn a_submodule_with_no_remote_counts_every_commit() {
    let setup = Setup::new();
    setup.git(NET, &["remote", "remove", "origin"]);
    assert_eq!(setup.commits(), one(NET, 2));
}

#[test]
fn a_tag_doesnt_make_a_commit_safe() {
    let setup = Setup::new();
    setup.commit_in(NET, "Release");
    setup.git(NET, &["tag", "v2"]);
    setup.worktree.commit("Use the new net");
    assert_eq!(setup.commits(), one(NET, 1));
}

#[test]
fn work_on_another_branch_and_in_a_stash_counts() {
    let setup = Setup::new();
    let pinned = setup.git(NET, &["rev-parse", "HEAD"]);
    setup.git(NET, &["switch", "-q", "-c", "other"]);
    setup.commit_in(NET, "Other");
    setup.git(NET, &["checkout", "-q", "--detach", &pinned]);
    assert_eq!(setup.commits(), one(NET, 1));
    setup.worktree.write("libs/net/README.md", "# changed\n");
    setup.git(NET, &["stash", "-q"]);
    let work = setup.work();
    assert!(work.files.is_empty());
    assert_eq!(setup.commits(), one(NET, 3));
}

#[test]
fn a_commit_only_the_repo_points_to_counts() {
    let setup = Setup::new();
    let pinned = setup.git(NET, &["rev-parse", "HEAD"]);
    setup.commit_in(NET, "On no branch");
    setup.worktree.commit("Use the new net");
    setup.git(NET, &["checkout", "-q", "--detach", &pinned]);
    setup.worktree.commit("Use the old net");
    assert_eq!(setup.commits(), one(NET, 1));
}

#[test]
fn a_repo_that_hides_its_submodules_changes_nothing() {
    let setup = Setup::new();
    let pinned = setup.git(NET, &["rev-parse", "HEAD"]);
    setup.commit_in(NET, "On no branch");
    setup.worktree.commit("Use the new net");
    setup.git(NET, &["checkout", "-q", "--detach", &pinned]);
    setup.worktree.commit("Use the old net");
    setup
        .worktree
        .git(&["config", "diff.ignoreSubmodules", "all"]);
    assert_eq!(setup.commits(), one(NET, 1));
}

#[test]
fn a_submodule_that_left_the_worktree_still_counts() {
    let setup = Setup::new();
    setup.commit_in(INNER, "Deep");
    setup.commit_in(NET, "Mine");
    setup.worktree.git(&["rm", "-q", "-f", NET]);
    setup.worktree.commit("Remove net");
    assert!(!setup.worktree.path().join(NET).exists());
    assert_eq!(
        setup.commits(),
        [(NET.to_string(), 1), (INNER.to_string(), 1)]
    );
}

#[test]
fn a_submodule_with_its_own_git_folder_counts() {
    let setup = Setup::not_checked_out();
    let net = setup.worktree.path().join(NET);
    git_in(&net, &["init", "-q"]);
    let args = ["commit", "-q", "--allow-empty", "-m", "Mine"];
    git_in(&net, &args);
    assert_eq!(setup.commits(), one(NET, 1));
}

#[test]
fn a_worktree_folder_that_is_gone_still_has_its_submodule_commits() {
    let setup = Setup::new();
    setup.commit_in(NET, "Mine");
    setup.worktree.commit("Use the new net");
    let worktree = setup.worktree.path().to_path_buf();
    fs::remove_dir_all(&worktree).unwrap();
    let work = setup.work();
    assert_eq!(setup.commits(), one(NET, 1));
    fs::create_dir(&worktree).unwrap();
    assert_eq!(setup.work(), work);
    let kept = remove::remove(&setup.worktree.takods_git(), &setup.worktree.removal).unwrap();
    assert_eq!(kept[0].branch, BRANCH);
    assert_eq!(setup.loss(), Loss::Nothing);
}

#[test]
fn the_revision_follows_submodule_commits() {
    let setup = Setup::new();
    setup.commit_in(NET, "One");
    setup.worktree.commit("Use the new net");
    let before = setup.work();
    assert_eq!(setup.work(), before);
    setup.git(NET, &["switch", "-q", "-c", "other"]);
    assert_eq!(setup.work(), before);
    setup.git(
        NET,
        &["commit", "-q", "--allow-empty", "--amend", "-m", "Other"],
    );
    assert_ne!(setup.work().revision, before.revision);
}

#[test]
fn a_git_folder_that_cant_be_read_is_an_error() {
    let setup = Setup::new();
    let git_dir = setup.git(NET, &["rev-parse", "--absolute-git-dir"]);
    fs::write(Path::new(&git_dir).join("HEAD"), "broken\n").unwrap();
    assert!(of(&setup.worktree.takods_git(), &setup.worktree.removal).is_err());
}

#[test]
fn a_commit_whose_parent_is_missing_is_an_error() {
    let setup = Setup::new();
    setup.commit_in(NET, "One");
    let lost = setup.git(NET, &["rev-parse", "HEAD"]);
    setup.commit_in(NET, "Two");
    let git_dir = setup.git(NET, &["rev-parse", "--absolute-git-dir"]);
    let object = format!("objects/{}/{}", &lost[..2], &lost[2..]);
    fs::remove_file(Path::new(&git_dir).join(object)).unwrap();
    assert!(of(&setup.worktree.takods_git(), &setup.worktree.removal).is_err());
}

#[test]
fn ignored_files_in_submodules_count() {
    let setup = Setup::new();
    for submodule in [NET, INNER] {
        let args = [
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "info/exclude",
        ];
        let exclude = setup.git(submodule, &args);
        fs::create_dir_all(Path::new(&exclude).parent().unwrap()).unwrap();
        fs::write(exclude, ".env\n").unwrap();
        setup
            .worktree
            .write(&format!("{submodule}/.env"), "TOKEN=example\n");
    }
    assert_eq!(
        setup.work().ignored,
        ["libs/net/.env", "libs/net/deep/inner/.env"]
    );
}

#[test]
fn a_new_file_a_submodule_hides_from_the_repo_counts() {
    let setup = Setup::new();
    let hide = ["config", "status.showUntrackedFiles", "no"];
    setup.git(NET, &hide);
    setup.worktree.write("libs/net/new.txt", "mine\n");
    let before = setup.work();
    assert_eq!(before.files, [NET]);
    setup.worktree.write("libs/net/new.txt", "mine, and more\n");
    assert_ne!(setup.work().revision, before.revision);
}
