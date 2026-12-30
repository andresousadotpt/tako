use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::host::{RealHost, wait_until};

const GIT: &str = "/usr/bin/git";

pub struct SignedInGit {
    folder: tempfile::TempDir,
}

impl SignedInGit {
    pub fn to(host: &dyn RealHost) -> SignedInGit {
        let git = SignedInGit {
            folder: tempfile::tempdir().unwrap(),
        };
        let settings = git.folder.path().join("settings");
        let script = format!(
            "#!/bin/sh\nexport GIT_CONFIG_GLOBAL='{}' GIT_CONFIG_NOSYSTEM=1\nexec {GIT} \"$@\"\n",
            settings.display()
        );
        fs::write(git.program(), script).unwrap();
        fs::set_permissions(git.program(), Permissions::from_mode(0o755)).unwrap();
        let helper = format!("credential.https://{}.helper", host.name());
        let sign_in = format!("!'{}' auth git-credential", host.cli().display());
        for (name, value) in [
            ("user.name", "Example"),
            ("user.email", "example@example.com"),
            ("init.defaultBranch", "main"),
            (helper.as_str(), sign_in.as_str()),
        ] {
            git.run(Path::new("/"), &["config", "--global", name, value]);
        }
        git
    }

    pub fn program(&self) -> PathBuf {
        self.folder.path().join("git")
    }

    fn try_run(&self, folder: &Path, args: &[&str]) -> Result<String, String> {
        let mut command = Command::new(self.program());
        takod::ignore_inherited_repo(&mut command);
        let output = command
            .arg("-C")
            .arg(folder)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .unwrap();
        if output.status.success() {
            Ok(String::from_utf8(output.stdout).unwrap().trim().to_string())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).into_owned())
        }
    }

    pub fn run(&self, folder: &Path, args: &[&str]) -> String {
        self.try_run(folder, args)
            .unwrap_or_else(|error| panic!("git {args:?} failed: {error}"))
    }
}

pub struct YourClone {
    folder: tempfile::TempDir,
}

impl YourClone {
    pub fn pushed_to(git: &SignedInGit, page: &str) -> YourClone {
        let clone = YourClone {
            folder: tempfile::tempdir().unwrap(),
        };
        let run = |args: &[&str]| git.run(clone.path(), args);
        run(&["init", "-q"]);
        fs::write(clone.path().join("README.md"), "# A test of tako\n").unwrap();
        run(&["add", "--all"]);
        run(&["commit", "-q", "-m", "First"]);
        run(&["remote", "add", "origin", &format!("{page}.git")]);
        run(&["push", "-q", "origin", "main"]);
        run(&["remote", "set-head", "origin", "main"]);
        clone
    }

    pub fn path(&self) -> &Path {
        self.folder.path()
    }

    pub fn keep_rust_files_in_git_lfs(&self, git: &SignedInGit) {
        let run = |args: &[&str]| git.run(self.path(), args);
        run(&["lfs", "install", "--skip-repo"]);
        run(&["lfs", "track", "*.rs"]);
        run(&["add", ".gitattributes"]);
        run(&["commit", "-q", "-m", "Use Git LFS"]);
        run(&["push", "-q", "origin", "main"]);
    }

    pub fn push_to_a_fork(&self, git: &SignedInGit, page: &str) {
        let run = |args: &[&str]| git.run(self.path(), args);
        run(&["remote", "rename", "origin", "upstream"]);
        run(&["remote", "set-head", "upstream", "main"]);
        run(&["remote", "add", "origin", &format!("{page}.git")]);
        let main = ["ls-remote", "--exit-code", "origin", "refs/heads/main"];
        wait_until("the fork has the commits", || {
            git.try_run(self.path(), &main).is_ok()
        });
        run(&["fetch", "-q", "origin"]);
    }
}

pub struct OnTheHost {
    folder: tempfile::TempDir,
    pub client: String,
}

impl OnTheHost {
    pub fn read(git: &SignedInGit, page: &str, branch: &str) -> OnTheHost {
        let folder = tempfile::tempdir().unwrap();
        let url = format!("{page}.git");
        git.run(folder.path(), &["clone", "-q", "-b", branch, &url, "."]);
        let client = fs::read_to_string(folder.path().join("client.rs")).unwrap();
        OnTheHost { folder, client }
    }

    pub fn client_in_the_commit(&self, git: &SignedInGit) -> String {
        git.run(self.folder.path(), &["show", "HEAD:client.rs"])
    }
}
