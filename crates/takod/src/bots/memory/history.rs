use std::path::Path;

use crate::git::hooks::Hooks;
use crate::git::{Git, GitError, LOCAL_LIMIT};

const GIT_FOLDER: &str = ".git";
const ALL_BUT_THE_RUNS: [&str; 5] = ["add", "--all", "--", ".", ":(exclude)episodes"];
const TAKO: [&str; 4] = [
    "-c",
    "user.name=tako",
    "-c",
    "user.email=tako@localhost.invalid",
];

pub fn keep(git: &Git, folder: &Path, message: &str) -> Result<(), GitError> {
    let git = git.clone().with_no_settings().with_no_network();
    let store = folder.join(GIT_FOLDER);
    if !store.is_dir() {
        let init = ["init", "--quiet", "--template=", "--initial-branch=main"];
        git.read(folder, &init)?;
    }
    let git = git
        .with_store(&store, folder)
        .with_hooks(Hooks::Off, folder)?;
    git.write(folder, &ALL_BUT_THE_RUNS, LOCAL_LIMIT)?;
    let changed = git.read(folder, &["diff", "--cached", "--name-only", "-z"])?;
    if changed.is_empty() {
        return Ok(());
    }
    let commit = ["commit", "--quiet", "--no-gpg-sign", "-m", message];
    git.write(folder, &[&TAKO[..], &commit[..]].concat(), LOCAL_LIMIT)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::git::test_repo::{self, git_in};

    fn keep_in(folder: &Path, message: &str) {
        keep(&test_repo::git(), folder, message).unwrap();
    }

    #[test]
    fn each_change_is_one_commit_by_tako() {
        let folder = tempfile::tempdir().unwrap();
        let fact = folder.path().join("fact.md");
        fs::write(&fact, "one").unwrap();
        keep_in(folder.path(), "Save \"emails\"");
        fs::write(&fact, "two").unwrap();
        keep_in(folder.path(), "Change \"emails\"");
        keep_in(folder.path(), "Nothing");
        assert_eq!(
            git_in(folder.path(), &["log", "--format=%an %s"]),
            "tako Change \"emails\"\ntako Save \"emails\""
        );
    }

    #[test]
    fn a_run_isnt_in_the_history() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("episodes")).unwrap();
        fs::write(folder.path().join("episodes/run.md"), "said").unwrap();
        fs::write(folder.path().join("fact.md"), "one").unwrap();
        keep_in(folder.path(), "Save");
        assert_eq!(git_in(folder.path(), &["ls-files"]), "fact.md");
        fs::write(folder.path().join("episodes/run.md"), "said more").unwrap();
        keep_in(folder.path(), "Nothing");
        assert_eq!(git_in(folder.path(), &["log", "--format=%s"]), "Save");
    }

    #[test]
    fn a_planted_hook_never_runs() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("fact.md"), "one").unwrap();
        keep_in(folder.path(), "Save");
        let hooks = folder.path().join(".git/hooks");
        fs::create_dir_all(&hooks).unwrap();
        let hook = hooks.join("pre-commit");
        fs::write(&hook, "#!/bin/sh\ntouch ran\nexit 1\n").unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(folder.path().join("fact.md"), "two").unwrap();
        keep_in(folder.path(), "Change");
        assert!(!folder.path().join("ran").exists());
        assert_eq!(git_in(folder.path(), &["rev-list", "--count", "HEAD"]), "2");
    }
}
