use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tako_protocol::types::SessionId;

use super::hooks::Hooks;
use super::{Extra, Git, GitError, LOCAL_LIMIT, fields};

const REFERENCES: &str = "refs/tako/pull";
const FETCH_LIMIT: Duration = Duration::from_secs(300);
const FETCH: [&str; 9] = [
    "fetch",
    "--quiet",
    "--no-tags",
    "--no-prune",
    "--no-write-fetch-head",
    "--no-recurse-submodules",
    "--no-auto-maintenance",
    "--refmap=",
    "--",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commits {
    pub base: String,
    pub head: String,
}

pub struct Source<'a> {
    pub remote: &'a str,
    pub reference: &'a str,
    pub base: &'a str,
}

#[derive(Debug, Clone, Copy)]
enum Kept {
    Shown,
    Newest,
}

pub struct KeptPullRequest<'a> {
    pub git: &'a Git,
    pub folder: &'a Path,
    pub session: &'a SessionId,
    pub number: u64,
}

impl KeptPullRequest<'_> {
    pub fn fetch(&self, source: &Source) -> Result<Commits, GitError> {
        let newest = self.reference(Kept::Newest);
        let refspec = format!("+{}:{newest}", source.reference);
        self.fetch_only(source.remote, &refspec)?;
        if !self.has_commit(source.base)? {
            self.fetch_only(source.remote, source.base)?;
        }
        let head = format!("{newest}^{{commit}}");
        let head = self
            .git
            .read_line(self.folder, &["rev-parse", "--verify", &head])?;
        Ok(Commits {
            base: self.where_it_started(source.base, &head)?,
            head,
        })
    }

    fn fetch_only(&self, remote: &str, refspec: &str) -> Result<(), GitError> {
        let args = [&FETCH[..], &[remote, refspec]].concat();
        let extra = Extra {
            limit: Some(FETCH_LIMIT),
            ..Extra::default()
        };
        let git = self.git.with_hooks(Hooks::Off, self.folder)?;
        git.read_with(self.folder, &args, extra).map(|_| ())
    }

    fn has_commit(&self, commit: &str) -> Result<bool, GitError> {
        let commit = format!("{commit}^{{commit}}");
        let found = self
            .git
            .read_lines(self.folder, &["cat-file", "-e", &commit])?;
        Ok(found.is_some())
    }

    fn where_it_started(&self, base: &str, head: &str) -> Result<String, GitError> {
        let args = ["merge-base", base, head];
        let found = self.git.read_lines(self.folder, &args)?;
        found
            .and_then(|commits| commits.into_iter().next())
            .ok_or_else(|| fields::unreadable(&args))
    }

    pub fn show(&self, head: &str) -> Result<(), GitError> {
        let shown = self.reference(Kept::Shown);
        self.update_reference(&[&shown, head])
    }

    fn update_reference(&self, args: &[&str]) -> Result<(), GitError> {
        let args = [&["update-ref"], args].concat();
        self.git
            .with_hooks(Hooks::Off, self.folder)?
            .write(self.folder, &args, LOCAL_LIMIT)
    }

    pub fn count_new(&self, shown: &Commits, newest: &Commits) -> Result<u32, GitError> {
        if self.is_only_added_to(shown, newest)? {
            return self.count(&newest.head, &[&shown.head, &newest.base]);
        }
        let before = self.count(&shown.head, &[&shown.base])?;
        let now = self.count(&newest.head, &[&newest.base])?;
        Ok(now.saturating_sub(before))
    }

    fn is_only_added_to(&self, shown: &Commits, newest: &Commits) -> Result<bool, GitError> {
        let args = ["merge-base", &shown.head, &newest.head];
        let shared = self.git.read_lines(self.folder, &args)?;
        Ok(shared.is_some_and(|commits| commits.contains(&shown.head)))
    }

    fn count(&self, head: &str, seen: &[&str]) -> Result<u32, GitError> {
        let seen: Vec<String> = seen.iter().map(|commit| format!("^{commit}")).collect();
        let mut args = vec!["rev-list", "--count", head];
        args.extend(seen.iter().map(String::as_str));
        args.push("--");
        let count = self.git.read_line(self.folder, &args)?;
        count.parse().map_err(|_| fields::unreadable(&args))
    }

    pub fn forget(&self) -> Result<(), GitError> {
        let of_the_session = format!("{REFERENCES}/{}/{}/", self.number, self.session);
        let list = ["for-each-ref", "--format=%(refname)", &of_the_session];
        let references = self.git.read_lines(self.folder, &list)?;
        for reference in references.unwrap_or_default() {
            self.update_reference(&["-d", &reference])?;
        }
        Ok(())
    }

    fn reference(&self, kept: Kept) -> String {
        let name = match kept {
            Kept::Shown => "shown",
            Kept::Newest => "newest",
        };
        format!("{REFERENCES}/{}/{}/{name}", self.number, self.session)
    }
}

pub fn is_commit_id(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    const NUMBER: u64 = 88;
    const REFERENCE: &str = "refs/pull/88/head";

    struct Setup {
        theirs: TestRepo,
        yours: TestRepo,
        started_at: String,
        git: Git,
    }

    impl Setup {
        fn new() -> Setup {
            let theirs = TestRepo::with_a_commit();
            let yours = TestRepo::with_a_commit();
            let url = theirs.path().to_string_lossy().into_owned();
            yours.git(&["remote", "add", "origin", &url]);
            let started_at = theirs.git(&["rev-parse", "HEAD"]);
            Setup {
                theirs,
                yours,
                started_at,
                git: test_repo::git(),
            }
        }

        fn push(&self, path: &str) -> String {
            self.theirs.write(path, "one\n");
            self.theirs.commit(path);
            let head = self.theirs.git(&["rev-parse", "HEAD"]);
            self.theirs.git(&["update-ref", REFERENCE, &head]);
            head
        }

        fn kept<'a>(&'a self, session: &'a SessionId) -> KeptPullRequest<'a> {
            KeptPullRequest {
                git: &self.git,
                folder: self.yours.path(),
                session,
                number: NUMBER,
            }
        }

        fn fetch(&self, base: &str) -> Commits {
            let source = Source {
                remote: "origin",
                reference: REFERENCE,
                base,
            };
            self.kept(&session("api")).fetch(&source).unwrap()
        }

        fn kept_references(&self) -> Vec<String> {
            let printed = self
                .yours
                .git(&["for-each-ref", "--format=%(refname)", REFERENCES]);
            printed.lines().map(str::to_string).collect()
        }
    }

    fn session(name: &str) -> SessionId {
        SessionId(name.to_string())
    }

    #[test]
    fn starts_where_its_branch_left_the_base_branch() {
        let setup = Setup::new();
        setup.theirs.git(&["checkout", "-q", "-b", "fix"]);
        let head = setup.push("fix.rs");
        setup.theirs.git(&["checkout", "-q", "main"]);
        setup.theirs.write("main.rs", "two\n");
        setup.theirs.commit("Main moves on");
        let newest_base = setup.theirs.git(&["rev-parse", "HEAD"]);
        let expected = Commits {
            base: setup.started_at.clone(),
            head,
        };
        assert_eq!(setup.fetch(&newest_base), expected);
        assert_eq!(setup.fetch(&setup.started_at), expected);
    }

    #[test]
    fn a_fetch_changes_nothing_else_in_your_repo() {
        let setup = Setup::new();
        let every_pull_request = "+refs/pull/*/head:refs/remotes/origin/pull/*";
        let add = ["config", "--add", "remote.origin.fetch", every_pull_request];
        setup.yours.git(&add);
        let before = setup.yours.git(&["for-each-ref"]);
        setup.push("fix.rs");
        setup.fetch(&setup.started_at);
        assert_eq!(setup.kept_references(), ["refs/tako/pull/88/api/newest"]);
        setup.kept(&session("api")).forget().unwrap();
        assert_eq!(setup.yours.git(&["for-each-ref"]), before);
        assert_eq!(setup.yours.git(&["status", "--porcelain"]), "");
        assert!(!setup.yours.path().join(".git/FETCH_HEAD").exists());
    }

    #[test]
    fn a_fetch_runs_no_hook() {
        let setup = Setup::new();
        let hook = "#!/bin/sh\ntouch hook-ran\n";
        setup
            .yours
            .write_program(".git/hooks/reference-transaction", hook);
        let set = |key: &str, value: &str| setup.yours.git(&["config", key, value]);
        set("hook.mark.command", "touch hook-ran #");
        set("hook.mark.event", "reference-transaction");
        let head = setup.push("fix.rs");
        setup.fetch(&setup.started_at);
        setup.kept(&session("api")).show(&head).unwrap();
        assert!(!setup.yours.path().join("hook-ran").exists());
        assert!(!setup.yours.path().join(".git/hook-ran").exists());
    }

    #[test]
    fn counts_only_the_commits_you_havent_seen() {
        let setup = Setup::new();
        setup.push("one.rs");
        let shown = setup.fetch(&setup.started_at);
        setup.push("two.rs");
        setup.push("three.rs");
        let newest = setup.fetch(&setup.started_at);
        let kept_by = session("api");
        let kept = setup.kept(&kept_by);
        assert_eq!(kept.count_new(&shown, &newest).unwrap(), 2);
        assert_eq!(kept.count_new(&newest, &shown).unwrap(), 0);
    }

    #[test]
    fn a_commit_that_took_the_place_of_another_isnt_new() {
        let setup = Setup::new();
        setup.push("one.rs");
        let shown = setup.fetch(&setup.started_at);
        let kept_by = session("api");
        let kept = setup.kept(&kept_by);
        kept.show(&shown.head).unwrap();
        setup.theirs.git(&["reset", "-q", "--hard", "HEAD~1"]);
        setup.push("instead.rs");
        let replaced = setup.fetch(&setup.started_at);
        assert_ne!(replaced.head, shown.head);
        assert_eq!(kept.count_new(&shown, &replaced).unwrap(), 0);
        setup.push("two.rs");
        let one_more = setup.fetch(&setup.started_at);
        assert_eq!(kept.count_new(&shown, &one_more).unwrap(), 1);
    }

    #[test]
    fn a_session_forgets_only_its_own_commits() {
        let setup = Setup::new();
        let head = setup.push("fix.rs");
        setup.fetch(&setup.started_at);
        for name in ["api", "api-2"] {
            setup.kept(&session(name)).show(&head).unwrap();
        }
        setup.kept(&session("api")).forget().unwrap();
        assert_eq!(setup.kept_references(), ["refs/tako/pull/88/api-2/shown"]);
    }

    #[test]
    fn only_a_whole_commit_id_is_one() {
        assert!(is_commit_id("9f2c4e1b7a3d5c6e8f0a1b2c3d4e5f6a7b8c9d0e"));
        assert!(!is_commit_id("9f2c4e1"));
        assert!(!is_commit_id("--upload-pack=touch-a-file-in-your-home-abc"));
        assert!(!is_commit_id(""));
    }
}
