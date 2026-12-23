use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;

use super::{Git, GitError, lfs, text};

const FILE: &str = ".lfsconfig";
const LIST: [&str; 3] = ["config", "--includes", "-l"];
const SAFE_IN_THE_REPO: [&str; 2] = ["lfs.pushurl", "lfs.url"];
const OWN_TRANSFER_AGENT: &str = ".standalonetransferagent";
const INSTEAD_OF: &str = ".insteadof";
const PUSH_INSTEAD_OF: &str = ".pushinsteadof";

#[derive(Debug, Default)]
pub struct LfsSettings {
    values: HashMap<String, Vec<String>>,
    is_unreadable: bool,
}

impl LfsSettings {
    pub fn read(git: &Git, worktree: &Path) -> Result<Option<LfsSettings>, GitError> {
        let yours = lines(&git.read(worktree, &LIST)?);
        let is_set_up = yours
            .iter()
            .any(|(key, value)| lfs::SETTINGS.contains(&key.as_str()) && !value.is_empty());
        if !is_set_up {
            return Ok(None);
        }
        let mut settings = LfsSettings::default();
        match of_the_repo(git, worktree)? {
            Some(lines) => settings.add(lines.into_iter().filter(|(key, _)| is_allowed(key))),
            None => settings.is_unreadable = true,
        }
        settings.add(yours);
        Ok(Some(settings))
    }

    pub fn push_url(&self, remote: &str) -> Option<String> {
        if self.is_unreadable || self.has_its_own_transfer_agent() {
            return None;
        }
        let of_the_remote = |name: &str| format!("remote.{remote}.{name}");
        let url = [
            "lfs.pushurl".to_string(),
            "lfs.url".to_string(),
            of_the_remote("lfspushurl"),
            of_the_remote("lfsurl"),
            of_the_remote("pushurl"),
            of_the_remote("url"),
        ]
        .iter()
        .find_map(|key| self.values.get(key)?.last())?;
        let url = self
            .replaced(url, PUSH_INSTEAD_OF)
            .or_else(|| self.replaced(url, INSTEAD_OF))
            .unwrap_or_else(|| url.clone());
        (!url.is_empty()).then_some(url)
    }

    fn add(&mut self, lines: impl IntoIterator<Item = (String, String)>) {
        for (key, value) in lines {
            self.values.entry(key).or_default().push(value);
        }
    }

    fn has_its_own_transfer_agent(&self) -> bool {
        self.values.iter().any(|(key, values)| {
            key.starts_with("lfs.")
                && key.ends_with(OWN_TRANSFER_AGENT)
                && values.last().is_some_and(|value| !value.is_empty())
        })
    }

    fn replaced(&self, url: &str, setting: &str) -> Option<String> {
        self.values
            .iter()
            .filter_map(|(key, starts)| {
                let new_start = key.strip_prefix("url.")?.strip_suffix(setting)?;
                Some(starts.iter().map(move |start| (start, new_start)))
            })
            .flatten()
            .filter(|(start, _)| !start.is_empty() && url.starts_with(*start))
            .max_by_key(|(start, _)| start.len())
            .map(|(start, new_start)| format!("{new_start}{}", &url[start.len()..]))
    }
}

type Line = (String, String);

fn of_the_repo(git: &Git, worktree: &Path) -> Result<Option<Vec<Line>>, GitError> {
    let list = |options: &[&str]| match git.read(worktree, &[&LIST[..], options].concat()) {
        Ok(printed) => Ok(Some(lines(&printed))),
        Err(GitError::Failed { .. }) => Ok(None),
        Err(error) => Err(error),
    };
    match std::fs::metadata(worktree.join(FILE)) {
        Ok(_) => list(&["-f", FILE]),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            for blob in [format!(":{FILE}"), format!("HEAD:{FILE}")] {
                let is_there = git.read_lines(worktree, &["cat-file", "-t", &blob])?;
                if is_there.is_some() {
                    return list(&["--blob", &blob]);
                }
            }
            Ok(Some(Vec::new()))
        }
        Err(_) => Ok(None),
    }
}

fn lines(printed: &[u8]) -> Vec<Line> {
    text(printed)
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

fn is_allowed(key: &str) -> bool {
    if key.starts_with("remote.") {
        return key.ends_with(".lfsurl") || key.split('.').count() != 3;
    }
    SAFE_IN_THE_REPO.contains(&key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    const GIT_URL: &str = "https://git.example.com/acme/api.git";
    const LFS_URL: &str = "https://lfs.example.com/acme/api";

    fn repo_with(settings: &[(&str, &str)]) -> TestRepo {
        let repo = TestRepo::with_a_commit();
        repo.git(&["remote", "add", "origin", GIT_URL]);
        repo.git(&["config", "filter.lfs.process", "git-lfs filter-process"]);
        for (name, value) in settings {
            repo.git(&["config", "--add", name, value]);
        }
        repo
    }

    fn push_url(repo: &TestRepo) -> Option<String> {
        LfsSettings::read(&test_repo::git(), repo.path())
            .unwrap()
            .unwrap()
            .push_url("origin")
    }

    #[test]
    fn a_repo_with_no_lfs_filter_has_no_lfs_settings() {
        let repo = TestRepo::with_a_commit();
        repo.git(&["config", "lfs.url", LFS_URL]);
        repo.git(&["config", "filter.lfs.process", ""]);
        repo.git(&["config", "filter.lfs.clean", ""]);
        let settings = LfsSettings::read(&test_repo::git(), repo.path()).unwrap();
        assert!(settings.is_none());
    }

    #[test]
    fn each_setting_beats_the_ones_after_it() {
        let in_order = [
            "lfs.pushurl",
            "lfs.url",
            "remote.origin.lfspushurl",
            "remote.origin.lfsurl",
            "remote.origin.pushurl",
        ];
        for first in 0..in_order.len() {
            let settings: Vec<(&str, String)> = in_order[first..]
                .iter()
                .map(|name| (*name, format!("https://{name}.example.com/a/b")))
                .collect();
            let settings: Vec<(&str, &str)> = settings
                .iter()
                .map(|(name, url)| (*name, url.as_str()))
                .collect();
            assert_eq!(
                push_url(&repo_with(&settings)).as_deref(),
                Some(settings[0].1)
            );
        }
        assert_eq!(push_url(&repo_with(&[])).as_deref(), Some(GIT_URL));
    }

    #[test]
    fn the_repos_file_counts_from_the_worktree_the_index_and_the_last_commit() {
        let repo = repo_with(&[]);
        let write = |url: &str| repo.write(FILE, format!("[lfs]\n\turl = {url}\n"));
        write("https://committed.example.com/a/b");
        repo.commit("Add");
        write("https://staged.example.com/a/b");
        repo.git(&["add", FILE]);
        let file = write(LFS_URL);
        assert_eq!(push_url(&repo).as_deref(), Some(LFS_URL));
        std::fs::remove_file(file).unwrap();
        let staged = Some("https://staged.example.com/a/b");
        assert_eq!(push_url(&repo).as_deref(), staged);
        repo.git(&["rm", "-q", "--cached", FILE]);
        let committed = Some("https://committed.example.com/a/b");
        assert_eq!(push_url(&repo).as_deref(), committed);
        repo.git(&["config", "lfs.url", LFS_URL]);
        assert_eq!(push_url(&repo).as_deref(), Some(LFS_URL));
    }

    #[test]
    fn the_repos_file_sets_only_what_git_lfs_lets_it() {
        let repo = repo_with(&[]);
        let other = "https://other.example.com/a/b";
        let ignored = format!(
            "[remote \"origin\"]\n\tlfspushurl = {other}\n\tpushurl = {other}\n[url \"{other}\"]\n\tinsteadOf = {GIT_URL}\n"
        );
        repo.write(FILE, &ignored);
        assert_eq!(push_url(&repo).as_deref(), Some(GIT_URL));
        let allowed = format!("{ignored}[remote \"origin\"]\n\tlfsurl = {LFS_URL}\n");
        repo.write(FILE, allowed);
        assert_eq!(push_url(&repo).as_deref(), Some(LFS_URL));
    }

    #[test]
    fn the_longest_start_is_replaced_and_the_one_for_pushes_first() {
        let repo = repo_with(&[
            ("lfs.url", LFS_URL),
            ("url.https://short.example.com/.insteadOf", "https://"),
            (
                "url.https://long.example.com/.insteadOf",
                "https://lfs.example.com/",
            ),
        ]);
        let long = Some("https://long.example.com/acme/api");
        assert_eq!(push_url(&repo).as_deref(), long);
        let for_pushes = "url.https://push.example.com/.pushInsteadOf";
        repo.git(&["config", for_pushes, "https://lfs."]);
        let pushed = Some("https://push.example.com/example.com/acme/api");
        assert_eq!(push_url(&repo).as_deref(), pushed);
    }

    #[test]
    fn a_place_nobody_can_tell_is_none() {
        assert_eq!(push_url(&repo_with(&[("lfs.url", "")])), None);
        for agent in [
            "lfs.standalonetransferagent",
            "lfs.https://lfs.example.com.standalonetransferagent",
        ] {
            assert_eq!(push_url(&repo_with(&[(agent, "other")])), None, "{agent}");
        }
        let broken = repo_with(&[("lfs.url", LFS_URL)]);
        broken.write(FILE, "[lfs\n");
        assert_eq!(push_url(&broken), None);
    }
}
