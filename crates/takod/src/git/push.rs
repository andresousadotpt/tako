use std::path::Path;

use super::hooks::Hooks;
use super::process::Finished;
use super::{CHECKOUT_LIMIT, Git, GitError, shown_command, text};

const PUSH: [&str; 5] = [
    "push",
    "--porcelain",
    "--no-follow-tags",
    "--recurse-submodules=no",
    "--",
];
const REFUSED: &str = "!\t";
const NOT_IN_YOUR_BRANCH: [&str; 2] = ["[rejected] (non-fast-forward)", "[rejected] (fetch first)"];

pub struct Push<'a> {
    pub remote: &'a str,
    pub commit: &'a str,
    pub branch: &'a str,
}

#[derive(Debug)]
pub enum PushError {
    Rejected {
        command: String,
        exit: Option<i32>,
        output: String,
    },
    Git(GitError),
}

pub fn push(git: &Git, worktree: &Path, push: &Push, hooks: Hooks) -> Result<(), PushError> {
    let refspec = format!("{}:refs/heads/{}", push.commit, push.branch);
    let args = [&PUSH[..], &[push.remote, &refspec]].concat();
    let finished = git
        .with_hooks(hooks, worktree)
        .and_then(|git| git.finish_write(worktree, &args, CHECKOUT_LIMIT))
        .map_err(PushError::Git)?;
    if finished.status.success() {
        Ok(())
    } else {
        Err(failure(push, &finished))
    }
}

fn failure(push: &Push, finished: &Finished) -> PushError {
    let command = shown_command(&["push", push.remote, push.branch]);
    let refused = refused(&text(&finished.stdout));
    if let Some(reason) = refused
        .iter()
        .find_map(|reason| NOT_IN_YOUR_BRANCH.iter().find(|known| *known == reason))
    {
        return PushError::Rejected {
            command,
            exit: finished.status.code(),
            output: shown_rejection(push.branch, reason),
        };
    }
    let printed = text(&finished.stderr);
    let output = refused
        .iter()
        .map(|reason| shown_rejection(push.branch, reason))
        .chain((!printed.is_empty()).then_some(printed))
        .collect::<Vec<String>>()
        .join("\n");
    PushError::Git(GitError::Failed {
        command,
        exit: finished.status.code(),
        output,
    })
}

fn refused(printed: &str) -> Vec<String> {
    printed
        .lines()
        .filter_map(|line| line.strip_prefix(REFUSED)?.split('\t').nth(1))
        .map(str::to_string)
        .collect()
}

fn shown_rejection(branch: &str, reason: &str) -> String {
    match reason.split_once("] ") {
        Some((kind, why)) => format!("! {kind}] {branch} {why}"),
        None => format!("! {branch} {reason}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo, git_in};

    const BRANCH: &str = "tako/retry";

    struct Pushed {
        repo: TestRepo,
        remote: TestRepo,
    }

    fn repo_and_remote() -> Pushed {
        let repo = TestRepo::with_a_commit();
        let remote = TestRepo::bare();
        repo.git(&["remote", "add", "origin", &remote.path().to_string_lossy()]);
        Pushed { repo, remote }
    }

    impl Pushed {
        fn push(&self) -> Result<(), PushError> {
            self.push_with(Hooks::Off)
        }

        fn push_with(&self, hooks: Hooks) -> Result<(), PushError> {
            let head = self.repo.git(&["rev-parse", "HEAD"]);
            let what = Push {
                remote: "origin",
                commit: &head,
                branch: BRANCH,
            };
            push(&test_repo::git(), self.repo.path(), &what, hooks)
        }

        fn on_the_remote(&self) -> String {
            self.remote
                .git(&["for-each-ref", "--format=%(refname) %(objectname)"])
        }

        fn someone_else_pushes(&self) {
            let other = tempfile::tempdir().unwrap();
            let url = self.remote.path().to_string_lossy().into_owned();
            git_in(other.path(), &["clone", "-q", "-b", BRANCH, &url, "."]);
            std::fs::write(other.path().join("theirs.txt"), "theirs\n").unwrap();
            git_in(other.path(), &["add", "--all"]);
            git_in(other.path(), &["commit", "-q", "-m", "Theirs"]);
            git_in(other.path(), &["push", "-q", "origin", BRANCH]);
        }
    }

    #[test]
    fn pushes_one_commit_to_one_branch_and_no_tag() {
        let pushed = repo_and_remote();
        pushed.repo.git(&["tag", "-a", "v1", "-m", "v1"]);
        pushed.repo.git(&["config", "push.followTags", "true"]);
        pushed.push().unwrap();
        let head = pushed.repo.git(&["rev-parse", "HEAD"]);
        assert_eq!(
            pushed.on_the_remote(),
            format!("refs/heads/{BRANCH} {head}")
        );
        assert!(pushed.push().is_ok());
    }

    #[test]
    fn a_commit_someone_else_pushed_rejects_it() {
        let pushed = repo_and_remote();
        pushed.push().unwrap();
        pushed.someone_else_pushes();
        let theirs = pushed.on_the_remote();
        pushed.repo.write("mine.txt", "mine\n");
        pushed.repo.commit("Mine");
        let Err(PushError::Rejected {
            command, output, ..
        }) = pushed.push()
        else {
            panic!("the push wasn't rejected");
        };
        assert_eq!(command, format!("git push origin {BRANCH}"));
        assert_eq!(output, format!("! [rejected] {BRANCH} (fetch first)"));
        assert_eq!(pushed.on_the_remote(), theirs);
    }

    #[test]
    fn a_rewritten_branch_is_rejected_and_never_forced() {
        let pushed = repo_and_remote();
        pushed.push().unwrap();
        let before = pushed.on_the_remote();
        pushed
            .repo
            .git(&["commit", "-q", "--amend", "-m", "Rewritten"]);
        let Err(PushError::Rejected { output, .. }) = pushed.push() else {
            panic!("the push wasn't rejected");
        };
        assert_eq!(output, format!("! [rejected] {BRANCH} (non-fast-forward)"));
        assert_eq!(pushed.on_the_remote(), before);
    }

    #[test]
    fn a_push_the_remote_refuses_keeps_its_reason() {
        let pushed = repo_and_remote();
        pushed.remote.write_program(
            "hooks/pre-receive",
            "#!/bin/sh\necho not today >&2\nexit 1\n",
        );
        let Err(PushError::Git(error)) = pushed.push() else {
            panic!("the push isn't a git failure");
        };
        let text = error.to_string();
        assert!(
            text.starts_with(&format!("! [remote rejected] {BRANCH}")),
            "{text}"
        );
        assert!(text.contains("not today"), "{text}");
    }

    #[test]
    fn a_push_hook_runs_only_when_hooks_are_on() {
        let pushed = repo_and_remote();
        pushed
            .repo
            .write_program(".git/hooks/pre-push", "#!/bin/sh\nexit 1\n");
        assert!(matches!(
            pushed.push_with(Hooks::On),
            Err(PushError::Git(_))
        ));
        assert_eq!(pushed.on_the_remote(), "");
        assert!(pushed.push().is_ok());
    }

    #[test]
    fn a_push_hook_in_the_config_doesnt_run_when_hooks_are_off() {
        let pushed = repo_and_remote();
        let set = |key: &str, value: &str| pushed.repo.git(&["config", key, value]);
        set("hook.tests.command", "exit 1 #");
        set("hook.tests.event", "pre-push");
        assert!(pushed.push().is_ok());
    }

    #[test]
    fn a_missing_remote_is_a_git_failure() {
        let repo = TestRepo::with_a_commit();
        let what = Push {
            remote: "origin",
            commit: "HEAD",
            branch: BRANCH,
        };
        let result = push(&test_repo::git(), repo.path(), &what, Hooks::Off);
        assert!(matches!(
            result,
            Err(PushError::Git(GitError::Failed { .. }))
        ));
    }
}
