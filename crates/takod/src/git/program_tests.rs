use std::path::{Path, PathBuf};

use super::commit::commit_all;
use super::hooks::Hooks;
use super::test_repo::{self, TestRepo, git_command, git_in};
use super::{base_branch, changes, history, remote_head, status};
use crate::activity::turn_lines::WorktreeAtStart;
use crate::first_commit::repo_now::RepoNow;
use crate::folder_id;
use crate::worktrees::reading;
use crate::worktrees::test_worktree::TestWorktree;
use crate::worktrees::{loss, record};

const FILTERED: &str = "* filter=planted\n";
const POINTER: &str = ".git";

struct Planted {
    test: TestWorktree,
    tools: tempfile::TempDir,
}

impl Planted {
    fn in_a_worktree() -> Planted {
        Planted::in_the_worktree_of(TestRepo::with_your_name())
    }

    fn in_a_worktree_with_a_submodule() -> Planted {
        let repo = TestRepo::with_your_name();
        let submodule = TestRepo::with_a_commit();
        repo.add_submodule(&submodule, "mod");
        let planted = Planted::in_the_worktree_of(repo);
        planted.test.check_out_submodules();
        planted
    }

    fn in_the_worktree_of(repo: TestRepo) -> Planted {
        Planted {
            test: TestWorktree::of(repo),
            tools: tempfile::tempdir().unwrap(),
        }
    }

    fn mark(&self) -> PathBuf {
        self.tools.path().join("ran")
    }

    fn command(&self) -> String {
        format!("touch '{}'; cat", self.mark().display())
    }

    fn ran(&self) -> bool {
        self.mark().exists()
    }

    fn replace_the_git_file_in(&self, folder: &str) {
        let folder = self.test.path().join(folder);
        let git_folder = self.tools.path().join("git-folder");
        let head = git_in(&folder, &["rev-parse", "HEAD"]);
        let objects = [
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ];
        let objects = git_in(&folder, &objects);
        let made = git_folder.to_string_lossy();
        git_in(self.tools.path(), &["init", "-q", "--bare", &made]);
        std::fs::write(git_folder.join("objects/info/alternates"), objects + "\n").unwrap();
        std::fs::write(git_folder.join("HEAD"), head + "\n").unwrap();
        for (key, value) in [
            ("core.bare", "false"),
            ("user.name", "Someone"),
            ("user.email", "someone@example.com"),
        ] {
            git_in(&git_folder, &["config", key, value]);
        }
        self.plant_a_filter_in(&git_folder);
        std::fs::write(
            folder.join(POINTER),
            format!("gitdir: {}\n", git_folder.display()),
        )
        .unwrap();
        git_in(&folder, &["read-tree", "HEAD"]);
        std::fs::write(folder.join(".gitattributes"), FILTERED).unwrap();
        std::fs::write(folder.join("README.md"), "# a longer title\n").unwrap();
        std::fs::remove_file(self.mark()).ok();
    }

    fn plant_a_filter_in(&self, git_folder: &Path) {
        let command = self.command();
        git_in(git_folder, &["config", "filter.planted.clean", &command]);
    }

    fn plant_a_hook(&self, name: &str) {
        let hook = self.test.path().join("hooks").join(name);
        self.test.write(
            &format!("hooks/{name}"),
            &format!("#!/bin/sh\n{} >/dev/null\n", self.command()),
        );
        crate::worktrees::test_worktree::set_mode(&hook, 0o755);
        self.test.repo.git(&["config", "core.hooksPath", "hooks"]);
    }

    fn commit(&self) -> String {
        let git = self.test.takods_git();
        commit_all(&git, self.test.path(), "Save", Hooks::Off).unwrap()
    }

    fn committed_files(&self) -> String {
        let branch = &self.test.removal.branch;
        let show = ["show", "--format=", "--name-only", branch];
        self.test.repo.git(&show)
    }
}

#[test]
fn a_program_in_the_config_of_a_replaced_git_folder_would_run() {
    let planted = Planted::in_a_worktree();
    planted.replace_the_git_file_in("");
    git_in(planted.test.path(), &["status", "--porcelain"]);
    assert!(planted.ran());
}

#[test]
fn reading_a_worktree_with_a_replaced_git_file_runs_no_program() {
    let planted = Planted::in_a_worktree();
    planted.replace_the_git_file_in("");
    let (git, test) = (planted.test.takods_git(), &planted.test);
    let status = status::read(&git, test.path()).unwrap();
    assert_eq!(status.head, test.removal.base);
    assert_eq!(status.entries.len(), 2);
    let read = reading::read(&git, test.path(), &test.removal.base).unwrap();
    assert_eq!(read.files.len(), 2);
    assert!(matches!(
        loss::of(&git, &test.removal).unwrap(),
        loss::Loss::Work(_)
    ));
    let start = WorktreeAtStart::read(&git, test.path()).unwrap();
    assert!(start.changes_since().unwrap().is_empty());
    assert!(!planted.ran());
}

#[test]
fn a_commit_with_a_replaced_git_file_runs_no_program_and_lands_in_the_repo() {
    let planted = Planted::in_a_worktree();
    planted.replace_the_git_file_in("");
    let head = planted.commit();
    assert!(!planted.ran());
    let branch = &planted.test.removal.branch;
    assert_eq!(planted.test.repo.git(&["rev-parse", branch]), head);
    assert_eq!(planted.committed_files(), ".gitattributes\nREADME.md");
}

#[test]
fn a_replaced_git_file_in_a_submodule_runs_no_program() {
    let planted = Planted::in_a_worktree_with_a_submodule();
    planted.replace_the_git_file_in("mod");
    let (git, test) = (planted.test.takods_git(), &planted.test);
    test.write("new.txt", "new\n");
    let read = reading::read(&git, test.path(), &test.removal.base).unwrap();
    assert!(read.files.contains_key("mod"));
    assert!(matches!(
        loss::of(&git, &test.removal).unwrap(),
        loss::Loss::Work(_)
    ));
    WorktreeAtStart::read(&git, test.path()).unwrap();
    planted.commit();
    assert!(!planted.ran());
    assert_eq!(planted.committed_files(), "new.txt");
}

#[test]
fn a_repo_an_arm_makes_in_its_worktree_runs_no_program_after_it_is_committed() {
    let planted = Planted::in_a_worktree();
    let (git, test) = (planted.test.takods_git(), &planted.test);
    let inner = test.path().join("inner");
    test.write("inner/README.md", "# inner\n");
    git_in(&inner, &["init", "-q"]);
    git_in(&inner, &["add", "."]);
    git_in(&inner, &["commit", "-q", "-m", "Inner"]);
    planted.plant_a_filter_in(&inner);
    git_in(&inner, &["read-tree", "HEAD"]);
    test.write("inner/.gitattributes", FILTERED);
    test.write("inner/README.md", "# new\n");
    planted.commit();
    assert_eq!(planted.committed_files(), "inner");
    let status = status::read(&git, test.path()).unwrap();
    assert_eq!(status.entries.len(), 1);
    assert!(status.entries[0].is_dirty_only_inside_a_submodule());
    planted.commit();
    assert!(!planted.ran());
}

#[test]
fn a_hook_an_arm_can_edit_doesnt_run_when_tako_reads_a_worktree() {
    let planted = Planted::in_a_worktree();
    planted.plant_a_hook("post-index-change");
    let (git, test) = (planted.test.takods_git(), &planted.test);
    changes::index_with(&git, test.path(), &["hooks/post-index-change"]).unwrap();
    changes::IndexOfACommit::read(&git, test.path(), "HEAD").unwrap();
    WorktreeAtStart::read(&git, test.path()).unwrap();
    assert!(!planted.ran());
}

#[test]
fn a_filter_in_your_own_config_still_runs() {
    let planted = Planted::in_a_worktree();
    let test = &planted.test;
    planted.plant_a_filter_in(test.repo.path());
    test.write(".gitattributes", FILTERED);
    test.write("README.md", "# new\n");
    status::read(&test.takods_git(), test.path()).unwrap();
    assert!(planted.ran());
}

#[test]
fn a_worktree_from_before_gets_its_git_folder_from_the_repo() {
    let planted = Planted::in_a_worktree();
    let test = &planted.test;
    std::fs::remove_dir_all(test.home.path().join("sessions")).unwrap();
    planted.replace_the_git_file_in("");
    let git = test.takods_git();
    assert!(status::read(&git, test.path()).is_err());
    record::keep(&git, test.repo.path(), test.path()).unwrap();
    let status = status::read(&git, test.path()).unwrap();
    assert_eq!(status.head, test.removal.base);
    assert!(!planted.ran());
}

const MISSING_COMMIT: &str = "1111111111111111111111111111111111111111";
const HEAD_COMMIT: [&str; 3] = ["rev-parse", "--verify", "HEAD^{commit}"];

struct PlantedRemote {
    folder: tempfile::TempDir,
    tools: tempfile::TempDir,
}

impl PlantedRemote {
    fn in_a_plain_folder() -> PlantedRemote {
        let planted = PlantedRemote {
            folder: tempfile::tempdir().unwrap(),
            tools: tempfile::tempdir().unwrap(),
        };
        let command = format!("touch '{}'; cat", planted.mark().display());
        planted.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("core.repositoryformatversion", "1"),
            ("extensions.partialClone", "planted"),
            ("remote.planted.url", "/no/such/repo"),
            ("remote.planted.promisor", "true"),
            ("remote.planted.uploadpack", &command),
        ] {
            planted.git(&["config", key, value]);
        }
        for reference in ["heads/main", "remotes/planted/main"] {
            let file = planted.path().join(".git/refs").join(reference);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, format!("{MISSING_COMMIT}\n")).unwrap();
        }
        assert!(!planted.ran());
        planted
    }

    fn path(&self) -> &Path {
        self.folder.path()
    }

    fn git(&self, args: &[&str]) {
        git_in(self.path(), args);
    }

    fn mark(&self) -> PathBuf {
        self.tools.path().join("ran")
    }

    fn ran(&self) -> bool {
        self.mark().exists()
    }

    fn is_plain(&self) -> bool {
        let git = tako_testkit::git_with_no_settings();
        let found = folder_id::identify(&git, self.tools.path(), self.path());
        found.unwrap().is_plain
    }
}

#[test]
fn a_program_of_a_planted_remote_would_run() {
    let planted = PlantedRemote::in_a_plain_folder();
    git_command(planted.path(), &HEAD_COMMIT).output().unwrap();
    assert!(planted.ran());
}

#[test]
fn identifying_a_plain_folder_runs_no_program_of_a_planted_remote() {
    let planted = PlantedRemote::in_a_plain_folder();
    assert!(planted.is_plain());
    assert!(!planted.ran());
}

#[test]
fn looking_for_the_first_commit_runs_no_program_of_a_planted_remote() {
    let planted = PlantedRemote::in_a_plain_folder();
    let url = "https://github.com/acme/api.git";
    planted.git(&["remote", "add", "origin", url]);
    assert!(planted.is_plain());
    assert!(!planted.ran());
    let now = RepoNow::of(&test_repo::git(), planted.path()).unwrap();
    assert!(now.can_get_a_first_commit());
    assert!(!planted.ran());
}

#[test]
fn the_history_tool_runs_no_program_of_a_planted_remote() {
    let planted = PlantedRemote::in_a_plain_folder();
    assert!(history::of(&test_repo::git(), planted.path(), ".").is_err());
    assert!(!planted.ran());
}

#[test]
fn looking_for_a_base_commit_runs_no_program_of_a_planted_remote() {
    let planted = PlantedRemote::in_a_plain_folder();
    let (git, folder) = (test_repo::git(), planted.path());
    let newest = remote_head::commit_of(&git, folder, "planted", "main");
    assert_eq!(newest.unwrap(), None);
    assert!(!planted.ran());
    let base = base_branch::BaseBranch {
        branch: "main".to_string(),
        remote: None,
    };
    let newest = base.commit_with(&git, folder, MISSING_COMMIT);
    assert_eq!(newest.unwrap(), None);
    assert!(!planted.ran());
    assert!(base_branch::is_ancestor(&git, folder, "HEAD", MISSING_COMMIT).is_err());
    assert!(!planted.ran());
}
