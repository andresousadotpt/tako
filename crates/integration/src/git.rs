use std::fs;
use std::path::Path;
use std::process::Command;

use takod::ignore_inherited_repo;

pub fn git(folder: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    ignore_inherited_repo(&mut command);
    let output = command
        .arg("-C")
        .arg(folder)
        .args([
            "-c",
            "user.name=Example",
            "-c",
            "user.email=example@example.com",
        ])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("can't run git");
    assert!(output.status.success(), "git {args:?} failed");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

pub fn new_repo() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    git(folder.path(), &["init", "--quiet"]);
    folder
}

pub fn repo_with_readme(text: &str) -> tempfile::TempDir {
    let repo = new_repo();
    fs::write(repo.path().join("README.md"), text).unwrap();
    git(repo.path(), &["add", "README.md"]);
    git(repo.path(), &["commit", "--quiet", "-m", text]);
    repo
}

pub fn add_remote(repo: &Path, url: &str) -> tempfile::TempDir {
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare"]);
    git(repo, &["remote", "add", "origin", url]);
    let remote_path = remote.path().to_string_lossy().into_owned();
    git(repo, &["push", "-q", &remote_path, "main"]);
    git(repo, &["config", "core.sshCommand", &ssh_to(remote.path())]);
    git(repo, &["config", "ssh.variant", "simple"]);
    git(repo, &["update-ref", "refs/remotes/origin/main", "main"]);
    let head = "refs/remotes/origin/HEAD";
    git(repo, &["symbolic-ref", head, "refs/remotes/origin/main"]);
    remote
}

pub fn branches(repo: &Path) -> Vec<String> {
    let args = ["for-each-ref", "--format=%(refname:short)"];
    let printed = git(repo, &args);
    printed.lines().map(str::to_string).collect()
}

fn ssh_to(remote: &Path) -> String {
    let git = "for command; do :; done; set -- $command; exec /usr/bin/git ${1#git-}";
    format!("/bin/sh -c '{git} \"$0\"' {}", remote.display())
}
