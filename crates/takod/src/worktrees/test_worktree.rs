use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::remove::Removal;
use super::{NewWorktree, WORKTREES, create};
use crate::git::Git;
use crate::git::test_repo::{self, ALLOW_FILES, TestRepo, git_in};

pub const BRANCH: &str = "tako/api/fake-1";

pub struct TestWorktree {
    pub home: tempfile::TempDir,
    pub repo: TestRepo,
    pub removal: Removal,
}

impl TestWorktree {
    pub fn new() -> TestWorktree {
        TestWorktree::of(TestRepo::with_a_commit())
    }

    pub fn of(repo: TestRepo) -> TestWorktree {
        let home = tempfile::tempdir().unwrap();
        let id = RepoId("github.com/acme/api".to_string());
        let session = SessionId("api".to_string());
        let new = NewWorktree::for_arm(
            home.path(),
            repo.path(),
            &id,
            &session,
            &ArmId("fake-1".to_string()),
        );
        let created = create(&git_of_takod(home.path()), &new).unwrap();
        let removal = Removal {
            worktrees: home.path().join(WORKTREES),
            session,
            worktree: created.worktree,
            folder: repo.path().to_path_buf(),
            repo: id,
            branch: created.branch,
            base: created.base,
        };
        TestWorktree {
            home,
            repo,
            removal,
        }
    }

    pub fn takods_git(&self) -> Git {
        git_of_takod(self.home.path())
    }

    pub fn check_out_submodules(&self) {
        let update = ["submodule", "--quiet", "update", "--init", "--recursive"];
        self.git(&[["-c", ALLOW_FILES].as_slice(), &update].concat());
    }

    pub fn path(&self) -> &Path {
        &self.removal.worktree
    }

    pub fn git(&self, args: &[&str]) -> String {
        git_in(self.path(), args)
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn ignore(&self, patterns: &str) {
        self.write(".gitignore", patterns);
        self.commit("Ignore files");
    }

    pub fn commit(&self, message: &str) {
        self.git(&["add", "--all"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    pub fn delete_the_repo(&self) {
        fs::remove_dir_all(self.repo.path()).unwrap();
    }
}

fn git_of_takod(home: &Path) -> Git {
    test_repo::git().with_worktrees_in(home)
}

pub fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}
