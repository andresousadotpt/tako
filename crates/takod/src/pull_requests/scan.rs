use std::path::Path;

use tako_protocol::pull_request::{MAX_SECRETS, PossibleSecret};
use tako_protocol::storage::RepoId;

use crate::git::patch::AddedLines;
use crate::git::{Git, GitError, unpushed};

pub type IdKey = [u8; 32];

pub struct Scan<'a> {
    pub git: &'a Git,
    pub worktree: &'a Path,
    pub repo: &'a RepoId,
    pub known_values: &'a [String],
    pub key: &'a IdKey,
}

impl Scan<'_> {
    pub fn everything(&self, head: &str) -> Result<Vec<PossibleSecret>, GitError> {
        let commits = unpushed::commits(self.git, self.worktree, head)?;
        let mut added = unpushed::lines_not_committed(self.git, self.worktree)?;
        added.extend(unpushed::lines_in_commits(
            self.git,
            self.worktree,
            &commits,
        )?);
        Ok(self.secrets_in(&added))
    }

    pub fn commits(&self, commits: &[String]) -> Result<Vec<PossibleSecret>, GitError> {
        let added = unpushed::lines_in_commits(self.git, self.worktree, commits)?;
        Ok(self.secrets_in(&added))
    }

    fn secrets_in(&self, added: &[AddedLines]) -> Vec<PossibleSecret> {
        let mut found: Vec<PossibleSecret> = Vec::new();
        for lines in added {
            for secret in self.secrets_in_lines(lines) {
                if !found.iter().any(|known| known.id == secret.id) {
                    found.push(secret);
                }
            }
        }
        found
    }

    fn secrets_in_lines(&self, added: &AddedLines) -> Vec<PossibleSecret> {
        tako_redact::secret_lines(&added.text, self.known_values)
            .into_iter()
            .map(|secret| {
                let index = u32::try_from(secret.index).unwrap_or(u32::MAX);
                let line = added.first_line.saturating_add(index);
                PossibleSecret {
                    id: self.id(&added.path, line, secret.exact),
                    repo: self.repo.clone(),
                    worktree: self.worktree.to_path_buf(),
                    path: added.path.clone(),
                    line,
                    text: secret.shown,
                    commit: added.commit.clone(),
                }
            })
            .collect()
    }

    fn id(&self, path: &str, line: u32, exact: &str) -> String {
        let mut hasher = blake3::Hasher::new_keyed(self.key);
        for part in [
            self.worktree.as_os_str().as_encoded_bytes(),
            path.as_bytes(),
            &line.to_be_bytes(),
            exact.trim_end().as_bytes(),
        ] {
            hasher.update(&part.len().to_be_bytes());
            hasher.update(part);
        }
        hasher.finalize().to_hex().to_string()
    }
}

pub fn keep_the_first(found: &mut Vec<PossibleSecret>) -> u32 {
    let more = found.len().saturating_sub(MAX_SECRETS);
    found.truncate(MAX_SECRETS);
    u32::try_from(more).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use tako_testkit::sample;

    use super::*;
    use crate::git::commit;
    use crate::git::hooks::Hooks;
    use crate::git::test_repo::{self, TestRepo};

    const KEY: IdKey = [7; 32];

    fn with_scan<T>(repo: &TestRepo, key: &IdKey, scan: impl Fn(Scan) -> T) -> T {
        scan(Scan {
            git: &test_repo::git(),
            worktree: repo.path(),
            repo: &RepoId("github.com/acme/api".to_string()),
            known_values: &["blue-door".to_string()],
            key,
        })
    }

    fn everything(repo: &TestRepo) -> Vec<PossibleSecret> {
        with_scan(repo, &KEY, |scan| scan.everything("HEAD").unwrap())
    }

    fn pushed_repo() -> TestRepo {
        let repo = TestRepo::with_your_name();
        repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        repo
    }

    #[test]
    fn names_the_file_and_the_line_and_never_the_secret() {
        let repo = pushed_repo();
        let token = sample::github_token();
        repo.write("a.ts", format!("one\nconst token = '{token}'\n"));
        let found = everything(&repo);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].path.as_str(), found[0].line), ("a.ts", 2));
        assert_eq!(found[0].text, "const token = '[REDACTED]'");
        assert_eq!(found[0].commit, None);
    }

    #[test]
    fn a_secret_keeps_its_id_when_tako_commits_it() {
        let repo = pushed_repo();
        repo.write("a.ts", "blue-door\n");
        let before = everything(&repo);
        let head = commit::commit_all(&test_repo::git(), repo.path(), "One", Hooks::Off).unwrap();
        let after = everything(&repo);
        assert_eq!(before[0].id, after[0].id);
        assert_eq!(after[0].commit.as_deref(), Some(head.as_str()));
        let other_key = with_scan(&repo, &[8; 32], |scan| scan.everything("HEAD").unwrap());
        assert_ne!(other_key[0].id, after[0].id);
    }

    #[test]
    fn a_secret_only_an_older_commit_has_still_shows() {
        let repo = pushed_repo();
        repo.write("a.ts", "blue-door\n");
        repo.commit("Add");
        repo.write("a.ts", "none\n");
        repo.commit("Remove");
        assert_eq!(everything(&repo).len(), 1);
        repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        assert!(everything(&repo).is_empty());
    }

    #[test]
    fn a_change_with_no_secret_finds_none() {
        let repo = pushed_repo();
        repo.write("a.ts", "const one = 1\n");
        assert!(everything(&repo).is_empty());
    }
}
