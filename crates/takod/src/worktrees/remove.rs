use std::fs::{self, DirEntry};
use std::io;
use std::path::{Path, PathBuf};

use tako_protocol::session::KeptBranch;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::BRANCH_PREFIX;
use super::place::{self, GIT_POINTER, Place, is_missing, refused};
use super::record;
use crate::git::hooks::Hooks;
use crate::git::{CHECKOUT_LIMIT, Git, GitError, LOCAL_LIMIT};

const ON_NO_BRANCH: [&str; 4] = ["--not", "--branches", "--tags", "--remotes"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub worktrees: PathBuf,
    pub session: SessionId,
    pub worktree: PathBuf,
    pub folder: PathBuf,
    pub repo: RepoId,
    pub branch: String,
    pub base: String,
}

pub fn remove(git: &Git, removal: &Removal) -> Result<Vec<KeptBranch>, GitError> {
    let git = &git.with_no_network();
    let place = place::of(removal)?;
    if place == Place::Empty {
        fs::remove_dir(&removal.worktree).map_err(GitError::Files)?;
    }
    let has_files = matches!(place, Place::Worktree { .. });
    if place == Place::Elsewhere || !has_files && is_missing(&removal.folder) {
        remove_empty_parents(removal);
        return Ok(Vec::new());
    }
    let removal = &with_the_repo_of_the_worktree(git, removal)?;
    let for_detached = format!("{}-detached", removal.branch);
    keep_detached_commits(git, removal, &for_detached)?;
    if has_files {
        delete_files(&removal.worktree).map_err(GitError::Files)?;
        point_to_the_git_folder(git, &removal.worktree)?;
    }
    remove_worktree(git, removal)?;
    remove_empty_parents(removal);
    let mut kept = Vec::new();
    for branch in [&removal.branch, &for_detached] {
        kept.extend(delete_if_merged(git, removal, branch)?);
    }
    Ok(kept)
}

pub fn remove_unchecked(removal: &Removal) -> Result<(), GitError> {
    if !place::of(removal)?.lost_its_repo(&removal.folder) {
        let reason = "can be checked again, so tako doesn't delete it unchecked";
        return Err(refused(&removal.worktree, reason));
    }
    delete_files(&removal.worktree)
        .and_then(|()| fs::remove_file(removal.worktree.join(GIT_POINTER)))
        .and_then(|()| fs::remove_dir(&removal.worktree))
        .map_err(GitError::Files)?;
    remove_empty_parents(removal);
    Ok(())
}

fn delete_files(worktree: &Path) -> io::Result<()> {
    for entry in fs::read_dir(worktree)? {
        let entry = entry?;
        if entry.file_name() != GIT_POINTER {
            delete_file_or_folder(&entry).map_err(|error| cant_delete(&entry.path(), &error))?;
        }
    }
    Ok(())
}

fn point_to_the_git_folder(git: &Git, worktree: &Path) -> Result<(), GitError> {
    let Some(git_folder) = git.git_folder_of(worktree)? else {
        return Ok(());
    };
    let pointer = worktree.join(GIT_POINTER);
    fs::remove_file(&pointer)
        .and_then(|()| fs::write(&pointer, git_folder.pointer()))
        .map_err(GitError::Files)
}

fn delete_file_or_folder(entry: &DirEntry) -> io::Result<()> {
    if entry.file_type()?.is_dir() {
        fs::remove_dir_all(entry.path())
    } else {
        fs::remove_file(entry.path())
    }
}

fn cant_delete(path: &Path, error: &io::Error) -> io::Error {
    let message = format!("Can't delete {}: {error}", path.display());
    io::Error::new(error.kind(), message)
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

fn keep_detached_commits(git: &Git, removal: &Removal, branch: &str) -> Result<(), GitError> {
    if removal.worktree.is_dir() {
        return keep_commits_of(git, &removal.worktree, "HEAD", branch);
    }
    match record::of(git, removal)? {
        Some(record) => keep_commits_of(git, &removal.folder, &record.head(), branch),
        None => Ok(()),
    }
}

fn keep_commits_of(git: &Git, folder: &Path, head: &str, branch: &str) -> Result<(), GitError> {
    if !has_a_commit(git, folder, head)? {
        return Ok(());
    }
    let count = [&["rev-list", "--count", head], ON_NO_BRANCH.as_slice()].concat();
    if git.read_line(folder, &count)? == "0" {
        return Ok(());
    }
    git.with_hooks(Hooks::Off, folder)?
        .write(folder, &["branch", branch, head], LOCAL_LIMIT)
}

fn has_a_commit(git: &Git, folder: &Path, head: &str) -> Result<bool, GitError> {
    let args = ["rev-parse", "--verify", "--quiet", head];
    Ok(git.read_lines(folder, &args)?.is_some())
}

fn remove_worktree(git: &Git, removal: &Removal) -> Result<(), GitError> {
    let path = removal.worktree.to_string_lossy();
    let args = ["worktree", "remove", "--force", "--force", &path];
    let git = git.with_hooks(Hooks::Off, &removal.folder)?;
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
        git.with_hooks(Hooks::Off, &removal.folder)?.write(
            &removal.folder,
            &["branch", "--quiet", "-D", branch],
            LOCAL_LIMIT,
        )?;
    }
    Ok(None)
}

pub fn delete_branch_at(git: &Git, removal: &Removal, commit: &str) -> Result<(), GitError> {
    let reference = format!("refs/heads/{}", removal.branch);
    let is_there = git.read_lines(
        &removal.folder,
        &["rev-parse", "--verify", "--quiet", &reference],
    )?;
    let checked_out = checked_out_in(git, &removal.folder, &reference)?;
    if is_there.is_none() || checked_out.is_some_and(|worktree| !worktree.is_empty()) {
        return Ok(());
    }
    git.with_hooks(Hooks::Off, &removal.folder)?.write(
        &removal.folder,
        &["update-ref", "-d", &reference, commit],
        LOCAL_LIMIT,
    )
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
    use std::os::unix::fs::symlink;

    use super::super::test_worktree::{BRANCH, TestWorktree, set_mode};
    use super::*;
    use crate::git::test_repo::TestRepo;

    impl TestWorktree {
        fn remove(&self) -> Vec<(String, u32)> {
            remove(&self.takods_git(), &self.removal)
                .unwrap()
                .into_iter()
                .map(|kept| (kept.branch, kept.commits))
                .collect()
        }

        fn commit_file(&self, name: &str) {
            self.write(name, "new\n");
            self.commit(name);
        }

        fn branches(&self) -> String {
            self.repo
                .git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])
        }
    }

    #[test]
    fn removes_the_worktree_its_empty_folders_and_the_branch() {
        let setup = TestWorktree::new();
        setup.write("new.txt", "new\n");
        assert_eq!(setup.remove(), []);
        assert!(!setup.home.path().join("worktrees/github.com").exists());
        assert!(setup.home.path().join("worktrees").is_dir());
        assert_eq!(setup.branches(), "main");
        let listed = setup.repo.git(&["worktree", "list", "--porcelain"]);
        assert!(!listed.contains("fake-1"), "{listed}");
    }

    #[test]
    fn keeps_a_branch_with_commits_that_arent_merged() {
        let setup = TestWorktree::new();
        setup.commit_file("one.txt");
        setup.commit_file("two.txt");
        setup.repo.git(&["branch", "tako/other/fake-2", BRANCH]);
        setup
            .repo
            .git(&["update-ref", "refs/remotes/origin/tako/api/fake-1", BRANCH]);
        assert_eq!(setup.remove(), [(BRANCH.to_string(), 2)]);
        assert!(setup.branches().contains(BRANCH));
    }

    #[test]
    fn deletes_a_branch_you_merged() {
        let setup = TestWorktree::new();
        setup.commit_file("one.txt");
        setup.repo.git(&["merge", "-q", "--no-ff", BRANCH]);
        assert_eq!(setup.remove(), []);
        assert_eq!(setup.branches(), "main");
    }

    #[test]
    fn a_merged_branch_goes_only_at_the_commit_that_was_merged() {
        let setup = TestWorktree::new();
        let merged = setup.git(&["rev-parse", "HEAD"]);
        setup.commit_file("later.txt");
        let last = setup.git(&["rev-parse", "HEAD"]);
        let delete = |commit: &str| delete_branch_at(&setup.takods_git(), &setup.removal, commit);
        delete(&last).unwrap();
        assert!(setup.branches().contains(BRANCH), "it's checked out");
        setup.git(&["switch", "-q", "--detach"]);
        assert!(delete(&merged).is_err());
        assert!(setup.branches().contains(BRANCH));
        delete(&last).unwrap();
        assert_eq!(setup.branches(), "main");
        delete(&last).unwrap();
    }

    #[test]
    fn commits_on_no_branch_get_one() {
        let setup = TestWorktree::new();
        setup.git(&["switch", "-q", "--detach"]);
        setup.commit_file("one.txt");
        assert_eq!(
            setup.remove(),
            [("tako/api/fake-1-detached".to_string(), 1)]
        );
    }

    #[test]
    fn commits_on_no_branch_get_one_when_the_worktree_folder_is_gone() {
        let setup = TestWorktree::new();
        setup.git(&["switch", "-q", "--detach"]);
        setup.commit_file("one.txt");
        fs::remove_dir_all(setup.path()).unwrap();
        assert_eq!(
            setup.remove(),
            [("tako/api/fake-1-detached".to_string(), 1)]
        );
    }

    #[test]
    fn a_second_removal_gives_the_same_answer() {
        let setup = TestWorktree::new();
        setup.commit_file("one.txt");
        let first = setup.remove();
        assert_eq!(setup.remove(), first);
    }

    #[test]
    fn a_worktree_folder_that_is_gone_is_no_error() {
        let setup = TestWorktree::new();
        fs::remove_dir_all(&setup.removal.worktree).unwrap();
        assert_eq!(setup.remove(), []);
        assert_eq!(setup.branches(), "main");
    }

    #[test]
    fn finds_the_right_clone_when_two_have_the_same_repo_id() {
        let mut setup = TestWorktree::new();
        let other_clone = TestRepo::with_a_commit();
        setup.removal.folder = other_clone.path().to_path_buf();
        assert_eq!(setup.remove(), []);
        assert_eq!(setup.branches(), "main");
    }

    #[test]
    fn a_repo_that_is_gone_with_its_worktree_leaves_nothing_to_do() {
        let setup = TestWorktree::new();
        fs::remove_dir_all(&setup.removal.worktree).unwrap();
        fs::remove_dir_all(setup.repo.path()).unwrap();
        assert_eq!(setup.remove(), []);
    }

    #[test]
    fn a_removal_that_fails_half_way_works_the_second_time() {
        let setup = TestWorktree::new();
        setup.ignore("cache/\n");
        setup.write("cache/locked/file", "kept\n");
        let locked = setup.path().join("cache/locked");
        set_mode(&locked, 0o555);
        assert!(remove(&setup.takods_git(), &setup.removal).is_err());
        assert!(locked.join("file").is_file());
        set_mode(&locked, 0o755);
        assert_eq!(setup.remove(), [(BRANCH.to_string(), 1)]);
        assert!(!setup.path().exists());
    }

    #[test]
    fn a_symlink_in_the_worktree_goes_and_what_it_points_to_stays() {
        for repo_is_gone in [false, true] {
            let setup = TestWorktree::new();
            let yours = tempfile::tempdir().unwrap();
            fs::write(yours.path().join("mine.txt"), "mine\n").unwrap();
            fs::create_dir(setup.path().join("deep")).unwrap();
            symlink(yours.path(), setup.path().join("link")).unwrap();
            symlink(yours.path(), setup.path().join("deep/link")).unwrap();
            if repo_is_gone {
                setup.delete_the_repo();
                remove_unchecked(&setup.removal).unwrap();
            } else {
                setup.remove();
            }
            assert!(!setup.path().exists());
            assert!(yours.path().join("mine.txt").is_file());
        }
    }

    #[test]
    fn a_worktree_that_is_a_symlink_is_refused() {
        let setup = TestWorktree::new();
        let yours = tempfile::tempdir().unwrap();
        fs::write(yours.path().join("mine.txt"), "mine\n").unwrap();
        fs::copy(
            setup.path().join(GIT_POINTER),
            yours.path().join(GIT_POINTER),
        )
        .unwrap();
        fs::remove_dir_all(setup.path()).unwrap();
        symlink(yours.path(), setup.path()).unwrap();
        assert!(remove(&setup.takods_git(), &setup.removal).is_err());
        setup.delete_the_repo();
        assert!(remove_unchecked(&setup.removal).is_err());
        assert!(yours.path().join("mine.txt").is_file());
    }

    #[test]
    fn a_folder_tako_didnt_make_is_refused() {
        let mut setup = TestWorktree::new();
        let yours = tempfile::tempdir().unwrap();
        let worktree = yours.path().join("mine");
        let path = worktree.to_string_lossy();
        setup
            .repo
            .git(&["worktree", "add", "-q", "-b", "mine", &path]);
        setup.removal.worktree = worktree.clone();
        assert!(remove(&setup.takods_git(), &setup.removal).is_err());
        assert!(worktree.join("README.md").is_file());
        assert!(setup.branches().contains("mine"));
    }

    #[test]
    fn a_pointer_an_arm_broke_doesnt_stop_the_removal() {
        let setup = TestWorktree::new();
        setup.write(GIT_POINTER, "gitdir: /no/such/repo/.git/worktrees/fake-1\n");
        assert_eq!(setup.remove(), []);
        assert!(!setup.path().exists());
        assert_eq!(setup.repo.git(&["worktree", "list"]).lines().count(), 1);
    }

    #[test]
    fn a_worktree_with_no_git_file_keeps_its_files() {
        let setup = TestWorktree::new();
        fs::remove_file(setup.path().join(GIT_POINTER)).unwrap();
        assert!(remove(&setup.takods_git(), &setup.removal).is_err());
        assert!(remove_unchecked(&setup.removal).is_err());
        assert!(setup.path().join("README.md").is_file());
    }

    #[test]
    fn delete_anyway_removes_the_worktree_and_its_empty_folders() {
        let setup = TestWorktree::new();
        setup.write("notes.txt", "new\n");
        setup.delete_the_repo();
        remove_unchecked(&setup.removal).unwrap();
        assert!(!setup.home.path().join("worktrees/github.com").exists());
        assert!(setup.home.path().join("worktrees").is_dir());
    }

    #[test]
    fn delete_anyway_refuses_a_repo_that_is_there() {
        let setup = TestWorktree::new();
        assert!(remove_unchecked(&setup.removal).is_err());
        fs::remove_dir_all(setup.repo.path().join(".git")).unwrap();
        assert!(remove_unchecked(&setup.removal).is_err());
        assert!(setup.path().join("README.md").is_file());
    }

    #[test]
    fn a_checked_removal_never_deletes_what_git_cant_read() {
        let setup = TestWorktree::new();
        setup.delete_the_repo();
        assert!(remove(&setup.takods_git(), &setup.removal).is_err());
        assert!(setup.path().join("README.md").is_file());
    }

    #[test]
    fn delete_anyway_that_fails_half_way_works_the_second_time() {
        let setup = TestWorktree::new();
        setup.write("cache/file", "kept\n");
        let locked = setup.path().join("cache");
        set_mode(&locked, 0o555);
        setup.delete_the_repo();
        assert!(remove_unchecked(&setup.removal).is_err());
        assert!(setup.path().join(GIT_POINTER).is_file());
        set_mode(&locked, 0o755);
        remove_unchecked(&setup.removal).unwrap();
        assert!(!setup.path().exists());
    }

    #[test]
    fn an_empty_worktree_folder_goes_too() {
        let setup = TestWorktree::new();
        fs::remove_dir_all(setup.path()).unwrap();
        fs::create_dir(setup.path()).unwrap();
        assert_eq!(setup.remove(), []);
        assert!(!setup.path().exists());
        assert_eq!(setup.branches(), "main");
    }
}
