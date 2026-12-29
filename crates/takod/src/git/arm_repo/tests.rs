use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use crate::folder_id;
use crate::git::commit::commit_all;
use crate::git::hooks::{self, Hooks};
use crate::git::push::{Push, push};
use crate::git::test_repo::{ALLOW_FILES, TestRepo, git_in, git_in_home};
use crate::git::{Git, GitError, LOCAL_LIMIT, status};
use crate::worktrees::reading;
use crate::worktrees::test_worktree::set_mode;
use crate::worktrees::{self, NewWorktree, Worktree};

const FILTERED: &str = "*.txt filter=planted\n";
const URL: &str = "https://github.com/acme/api.git";
const REPO: &str = "github.com/acme/api";

struct Arm {
    home: tempfile::TempDir,
    yours: tempfile::TempDir,
    tools: tempfile::TempDir,
    repo: PathBuf,
}

impl Arm {
    fn made_a_repo_in(repo: &str, listed: &str) -> Arm {
        let arm = Arm::in_no_listed_folder(repo);
        fs::create_dir_all(arm.yours.path().join(listed)).unwrap();
        arm.list(listed);
        arm
    }

    fn in_no_listed_folder(repo: &str) -> Arm {
        let yours = tempfile::tempdir().unwrap();
        let repo = yours.path().join(repo);
        fs::create_dir_all(&repo).unwrap();
        let arm = Arm {
            home: tempfile::tempdir().unwrap(),
            yours,
            tools: tempfile::tempdir().unwrap(),
            repo,
        };
        arm.git(&["init", "-q"]);
        arm.git(&["config", "user.name", "Example"]);
        arm.git(&["config", "user.email", "example@example.com"]);
        arm.write("a.txt", "one\n");
        arm.write(".gitattributes", FILTERED);
        arm.git(&["add", "."]);
        arm.git(&["commit", "-q", "-m", "First"]);
        arm
    }

    fn made_a_repo() -> Arm {
        Arm::made_a_repo_in("course", "course")
    }

    fn list(&self, folder: &str) {
        let folder = self.yours.path().join(folder);
        self.takods_git()
            .arm_folders()
            .add([folder.as_path()])
            .unwrap();
    }

    fn git(&self, args: &[&str]) -> String {
        git_in(&self.repo, args)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.repo.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn takods_git(&self) -> Git {
        git_in_home(self.home.path())
    }

    fn mark(&self) -> PathBuf {
        self.tools.path().join("ran")
    }

    fn ran(&self) -> bool {
        self.mark().exists()
    }

    fn command(&self) -> String {
        format!("touch '{}'; cat", self.mark().display())
    }

    fn plant_a_filter(&self) {
        for way in ["clean", "smudge"] {
            let name = format!("filter.planted.{way}");
            self.git(&["config", &name, &self.command()]);
        }
    }

    fn plant_a_hook(&self, name: &str) {
        let hook = self.write(
            &format!(".git/hooks/{name}"),
            &format!("#!/bin/sh\ntouch '{}'\n", self.mark().display()),
        );
        set_mode(&hook, 0o755);
    }

    fn plant_a_remote(&self) {
        for (name, value) in [
            ("core.repositoryformatversion", "1"),
            ("extensions.partialClone", "planted"),
            ("remote.planted.url", "/no/such/repo"),
            ("remote.planted.promisor", "true"),
            ("remote.planted.uploadpack", &self.command()),
        ] {
            self.git(&["config", name, value]);
        }
        let blob = self.git(&["rev-parse", "HEAD:a.txt"]);
        let (folder, file) = blob.split_at(2);
        fs::remove_file(self.repo.join(".git/objects").join(folder).join(file)).unwrap();
        assert!(!self.ran());
    }

    fn turn_hooks_on(&self) {
        let folder = self.home.path().join("repos").join(REPO);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("settings.yaml"), "git:\n  hooks: true\n").unwrap();
    }

    fn make_a_worktree(&self) -> Result<Worktree, GitError> {
        let new = NewWorktree::for_arm(
            self.home.path(),
            &self.repo,
            &RepoId(REPO.to_string()),
            &SessionId("course".to_string()),
            &ArmId("fake-1".to_string()),
        );
        worktrees::create(&self.takods_git(), &new)
    }

    fn status(&self) -> Result<usize, GitError> {
        let status = status::read(&self.takods_git(), &self.repo)?;
        Ok(status.entries.len())
    }

    fn assert_refused<T>(&self, result: Result<T, GitError>, because: &str) {
        match result {
            Err(GitError::Refused(refusal)) => {
                let shown = refusal.to_string();
                assert!(shown.contains(because), "{shown}");
                assert!(!shown.contains("touch"), "{shown}");
            }
            Err(error) => panic!("{error}"),
            Ok(_) => panic!("git ran"),
        }
        assert!(!self.ran());
    }
}

#[test]
fn a_new_worktree_runs_no_hook_of_the_repo() {
    let arm = Arm::made_a_repo();
    arm.plant_a_hook("post-checkout");
    arm.make_a_worktree().unwrap();
    assert!(!arm.ran());
    arm.git(&["worktree", "add", "-q", "../by-hand"]);
    assert!(arm.ran());
}

#[test]
fn a_new_worktree_runs_your_hooks_only_when_you_turn_them_on() {
    let yours = Arm::in_no_listed_folder("api");
    yours.plant_a_hook("post-checkout");
    yours.make_a_worktree().unwrap();
    assert!(!yours.ran());
    let yours = Arm::in_no_listed_folder("api");
    yours.plant_a_hook("post-checkout");
    yours.turn_hooks_on();
    yours.make_a_worktree().unwrap();
    assert!(yours.ran());
}

#[test]
fn a_new_worktree_runs_no_filter_an_arm_set() {
    let arm = Arm::made_a_repo();
    arm.plant_a_filter();
    arm.assert_refused(arm.make_a_worktree(), "filter.planted.clean");
}

#[test]
fn status_runs_no_filter_an_arm_set() {
    let arm = Arm::made_a_repo();
    arm.plant_a_filter();
    arm.write("a.txt", "two\n");
    arm.assert_refused(arm.status(), "filter.planted.clean");
}

#[test]
fn a_commit_runs_no_filter_an_arm_set() {
    let arm = Arm::made_a_repo();
    arm.plant_a_filter();
    arm.write("b.txt", "new\n");
    let committed = commit_all(&arm.takods_git(), &arm.repo, "Save", Hooks::Off);
    arm.assert_refused(committed, "filter.planted.clean");
}

#[test]
fn no_call_fetches_from_a_remote_an_arm_set() {
    let arm = Arm::made_a_repo();
    let base = arm.git(&["rev-parse", "HEAD"]);
    let worktree = arm.make_a_worktree().unwrap().worktree;
    arm.plant_a_remote();
    arm.write("a.txt", "two\n");
    let git = arm.takods_git();
    let diff = ["diff", "HEAD", "--", "a.txt"];
    arm.assert_refused(git.read(&arm.repo, &diff), "partialclone");
    arm.assert_refused(arm.status(), "partialclone");
    arm.assert_refused(reading::read(&git, &worktree, &base), "partialclone");
    let again = ["worktree", "add", "-q", "../again", &base];
    let again = git.write(&arm.repo, &again, LOCAL_LIMIT);
    arm.assert_refused(again, "partialclone");
}

#[test]
fn your_hooks_setting_doesnt_count_where_an_arm_made_the_repo() {
    let arm = Arm::made_a_repo();
    arm.turn_hooks_on();
    arm.git(&["remote", "add", "origin", URL]);
    for name in ["post-checkout", "pre-commit", "post-commit", "pre-push"] {
        arm.plant_a_hook(name);
    }
    let git = arm.takods_git();
    arm.make_a_worktree().unwrap();
    assert!(!arm.ran());
    arm.write("b.md", "new\n");
    let head = commit_all(&git, &arm.repo, "Save", Hooks::On).unwrap();
    assert!(!arm.ran());
    let other = TestRepo::bare();
    let what = Push {
        remote: &other.path().to_string_lossy(),
        commit: &head,
        branch: "main",
    };
    push(&git, &arm.repo, &what, Hooks::On).unwrap();
    assert_eq!(other.git(&["rev-parse", "main"]), head);
    assert!(!arm.ran());
    assert!(hooks::has_any(&git, &arm.repo).unwrap());
}

#[test]
fn a_filter_set_after_a_call_passed_stops_the_next_one() {
    let arm = Arm::made_a_repo();
    let git = arm.takods_git();
    let read = || status::read(&git, &arm.repo).map(|status| status.entries.len());
    assert_eq!(read().unwrap(), 0);
    assert_eq!(read().unwrap(), 0);
    arm.plant_a_filter();
    arm.write("a.txt", "two\n");
    arm.assert_refused(read(), "filter.planted.clean");
}

#[test]
fn a_worktree_follows_the_settings_of_its_repo() {
    let arm = Arm::made_a_repo();
    let base = arm.git(&["rev-parse", "HEAD"]);
    let worktree = arm.make_a_worktree().unwrap().worktree;
    fs::write(worktree.join("a.txt"), "two\n").unwrap();
    let git = arm.takods_git();
    assert!(reading::read(&git, &worktree, &base).is_ok());
    arm.plant_a_filter();
    let read = reading::read(&git, &worktree, &base);
    arm.assert_refused(read, "filter.planted.clean");
    let committed = commit_all(&git, &worktree, "Save", Hooks::On);
    arm.assert_refused(committed, "filter.planted.clean");
}

#[test]
fn a_repo_inside_a_listed_folder_is_checked_too() {
    let arm = Arm::made_a_repo_in("course/week-1", "course");
    assert_eq!(arm.status().unwrap(), 0);
    arm.plant_a_filter();
    arm.write("a.txt", "two\n");
    arm.assert_refused(arm.status(), "filter.planted.clean");
}

#[test]
fn a_repo_above_a_listed_folder_is_checked_there() {
    let arm = Arm::made_a_repo_in("course", "course/week-1");
    arm.plant_a_filter();
    let inside = arm.write("week-1/a.txt", "one\n");
    let read = status::read(&arm.takods_git(), inside.parent().unwrap());
    arm.assert_refused(read, "filter.planted.clean");
}

#[test]
fn a_repo_that_no_arm_could_change_keeps_its_settings() {
    let yours = Arm::in_no_listed_folder("api");
    fs::create_dir(yours.yours.path().join("course")).unwrap();
    yours.list("course");
    yours.plant_a_filter();
    yours.write("a.txt", "two\n");
    yours.status().unwrap();
    assert!(yours.ran());
}

#[test]
fn a_git_folder_with_nothing_in_it_doesnt_hide_the_repo_above() {
    let arm = Arm::made_a_repo();
    arm.plant_a_filter();
    arm.write("a.txt", "two\n");
    let inside = arm.repo.join("inside");
    fs::create_dir_all(inside.join(".git")).unwrap();
    assert!(status::read(&arm.takods_git(), &inside).is_err());
    assert!(!arm.ran());
}

#[test]
fn a_repo_that_leads_elsewhere_is_refused() {
    let elsewhere = |change: &dyn Fn(&Path, &Path)| {
        let arm = Arm::made_a_repo();
        let git_folder = arm.repo.join(".git");
        change(&git_folder, &arm.tools.path().join("git-folder"));
        arm.assert_refused(arm.status(), "leads to another folder");
    };
    elsewhere(&|git_folder, other| {
        fs::rename(git_folder, other).unwrap();
        fs::write(git_folder, format!("gitdir: {}\n", other.display())).unwrap();
    });
    elsewhere(&|git_folder, other| {
        fs::rename(git_folder, other).unwrap();
        symlink(other, git_folder).unwrap();
    });
    elsewhere(&|git_folder, other| {
        fs::write(
            git_folder.join("commondir"),
            other.to_string_lossy().as_bytes(),
        )
        .unwrap();
    });
}

#[test]
fn a_config_that_is_a_link_is_refused() {
    let arm = Arm::made_a_repo();
    let config = arm.repo.join(".git/config");
    let other = arm.tools.path().join("config");
    fs::rename(&config, &other).unwrap();
    symlink(&other, &config).unwrap();
    arm.assert_refused(arm.status(), "isn't a normal file");
}

#[test]
fn a_repo_with_no_files_of_its_own_is_refused() {
    let arm = Arm::made_a_repo();
    let bare = arm.repo.join("bare");
    arm.git(&["init", "-q", "--bare", &bare.to_string_lossy()]);
    let read = arm.takods_git().read(&bare, &["rev-parse", "--git-dir"]);
    arm.assert_refused(read, "no files of its own");
}

#[test]
fn a_worktree_you_made_by_hand_follows_the_settings_of_its_repo() {
    let arm = Arm::made_a_repo();
    let by_hand = arm.yours.path().join("by-hand");
    arm.git(&["worktree", "add", "-q", &by_hand.to_string_lossy()]);
    let read = || status::read(&arm.takods_git(), &by_hand);
    assert!(read().unwrap().entries.is_empty());
    arm.plant_a_filter();
    fs::write(by_hand.join("a.txt"), "two\n").unwrap();
    arm.assert_refused(read(), "filter.planted.clean");
    arm.git(&["config", "--remove-section", "filter.planted"]);
    let shared = arm.repo.join(".git/worktrees/by-hand/commondir");
    fs::write(shared, arm.tools.path().to_string_lossy().as_bytes()).unwrap();
    arm.assert_refused(read(), "leads to another folder");
}

#[test]
fn git_runs_nowhere_while_the_list_cant_be_read() {
    let yours = Arm::in_no_listed_folder("api");
    let list = yours.takods_git().arm_folders().file();
    fs::write(list, "folders: [").unwrap();
    yours.assert_refused(yours.status(), "its list of the folders where arms work");
}

#[test]
fn an_arm_can_make_a_repo_and_commit_there() {
    let arm = Arm::made_a_repo();
    arm.git(&["remote", "add", "origin", URL]);
    arm.write("b.txt", "new\n");
    assert_eq!(arm.status().unwrap(), 1);
    let git = arm.takods_git();
    let head = commit_all(&git, &arm.repo, "Save", Hooks::Off).unwrap();
    assert_eq!(arm.git(&["rev-parse", "HEAD"]), head);
    let worktree = arm.make_a_worktree().unwrap();
    assert!(worktree.worktree.join("b.txt").exists());
    assert_eq!(worktree.base, head);
}

#[test]
fn git_lfs_works_in_a_repo_an_arm_made() {
    let arm = Arm::made_a_repo();
    let program = arm.tools.path().join("git-lfs");
    fs::write(&program, "#!/bin/sh\nprintf '%s:' \"$1\"\ncat\n").unwrap();
    set_mode(&program, 0o755);
    for (name, value) in [
        ("lfs.repositoryformatversion", "0"),
        ("filter.lfs.clean", "git-lfs clean -- %f"),
        ("filter.lfs.smudge", "git-lfs smudge -- %f"),
        ("filter.lfs.required", "true"),
    ] {
        arm.git(&["config", name, value]);
    }
    arm.write(".gitattributes", "*.psd filter=lfs\n");
    arm.write("a.psd", "layers");
    let path = std::env::join_paths([arm.tools.path(), Path::new("/usr/bin"), Path::new("/bin")]);
    let git = arm.takods_git().with_search_path(path.unwrap());
    commit_all(&git, &arm.repo, "Save", Hooks::Off).unwrap();
    let stored = arm.git(&["cat-file", "blob", "HEAD:a.psd"]);
    assert_eq!(stored, "clean:layers");
}

#[test]
fn a_submodule_of_a_repo_an_arm_made_is_refused() {
    let arm = Arm::made_a_repo();
    let other = TestRepo::with_a_commit();
    let url = other.path().to_string_lossy();
    arm.git(&[
        "-c",
        ALLOW_FILES,
        "submodule",
        "--quiet",
        "add",
        &url,
        "mod",
    ]);
    arm.assert_refused(arm.status(), "submodule.mod");
}

#[test]
fn a_refused_repo_is_a_plain_folder_only_before_its_first_commit() {
    let arm = Arm::made_a_repo();
    arm.plant_a_filter();
    let git = tako_testkit::git_with_no_settings();
    let identify = || folder_id::identify(&git, arm.home.path(), &arm.repo);
    assert_eq!(identify(), None);
    let why = folder_id::why_git_doesnt_run(&git, arm.home.path(), &arm.repo);
    assert!(why.unwrap().to_string().contains("filter.planted.clean"));
    arm.git(&["pack-refs", "--all"]);
    assert_eq!(identify(), None);
    arm.git(&["symbolic-ref", "HEAD", "refs/heads/new"]);
    let found = identify().unwrap();
    assert!(found.is_plain && found.repo.is_a_folder());
    assert!(!arm.ran());
}
