use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use super::{Git, ignore_inherited_repo};
use crate::config::GIT;

const NO_HOME: &str = "/no/home";
pub const ALLOW_FILES: &str = "protocol.file.allow=always";

pub struct TestRepo {
    folder: tempfile::TempDir,
}

pub fn git() -> Git {
    git_of(&tako_testkit::git_with_no_settings())
}

pub fn git_of(program: &Path) -> Git {
    Git::new(program, Path::new(NO_HOME))
}

pub fn git_in_home(home: &Path) -> Git {
    Git::new(&tako_testkit::git_with_no_settings(), home).with_worktrees_in(home)
}

pub fn git_in(folder: &Path, args: &[&str]) -> String {
    let output = git_output(folder, args);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?} failed: {stderr}");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn git_output(folder: &Path, args: &[&str]) -> Output {
    git_command(folder, args).output().unwrap()
}

pub fn git_command(folder: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(GIT);
    ignore_inherited_repo(&mut command);
    command
        .arg("-C")
        .arg(folder)
        .args(["-c", "user.name=Example"])
        .args(["-c", "user.email=example@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(["-c", "init.defaultBranch=main"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

impl TestRepo {
    pub fn new() -> TestRepo {
        let folder = tempfile::tempdir().unwrap();
        git_in(folder.path(), &["init", "-q"]);
        TestRepo { folder }
    }

    pub fn with_a_commit() -> TestRepo {
        let repo = TestRepo::new();
        repo.write("README.md", "# api\n");
        repo.commit("First");
        repo
    }

    pub fn with_your_name() -> TestRepo {
        let repo = TestRepo::with_a_commit();
        repo.git(&["config", "user.name", "Example"]);
        repo.git(&["config", "user.email", "example@example.com"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo
    }

    pub fn bare() -> TestRepo {
        let folder = tempfile::tempdir().unwrap();
        git_in(folder.path(), &["init", "-q", "--bare"]);
        TestRepo { folder }
    }

    pub fn with_a_conflict_in(path: &str) -> TestRepo {
        let repo = TestRepo::new();
        repo.write(path, "base\n");
        repo.commit("First");
        repo.git(&["switch", "-q", "-c", "other"]);
        repo.write(path, "theirs\n");
        repo.commit("Theirs");
        repo.git(&["switch", "-q", "main"]);
        repo.write(path, "ours\n");
        repo.commit("Ours");
        let merged = git_output(repo.path(), &["merge", "-q", "other"]);
        assert!(!merged.status.success(), "the merge has no conflict");
        repo
    }

    pub fn with_a_submodule(path: &str) -> TestRepo {
        let repo = TestRepo::with_a_commit();
        repo.add_submodule(&TestRepo::with_a_commit(), path);
        repo
    }

    pub fn add_submodule(&self, other: &TestRepo, path: &str) {
        let url = other.path().to_string_lossy();
        self.git(&["-c", ALLOW_FILES, "submodule", "--quiet", "add", &url, path]);
        self.commit("Add a submodule");
    }

    pub fn path(&self) -> &Path {
        self.folder.path()
    }

    pub fn git(&self, args: &[&str]) -> String {
        git_in(self.path(), args)
    }

    pub fn write(&self, path: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    pub fn write_program(&self, path: &str, text: &str) -> PathBuf {
        let path = self.write(path, text);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    pub fn commit(&self, message: &str) -> String {
        self.git(&["add", "--all"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }
}
