use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::storage::RepoId;

use super::digest;
use super::files::{ConfigFile, Content};
use super::record::{self, repo_folder};
use crate::atomic;
use crate::yaml;

pub const HISTORY_FILE: &str = "trusted-before.yaml";
pub const COPIES_FOLDER: &str = "trusted-before";
pub const MOST_KEPT: usize = 20;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    files: BTreeMap<String, Vec<String>>,
}

impl History {
    pub fn has(&self, path: &str, hash: &str) -> bool {
        self.files
            .get(path)
            .is_some_and(|hashes| hashes.iter().any(|known| known == hash))
    }

    fn add(&mut self, path: &str, hash: String) {
        let hashes = self.files.entry(path.to_string()).or_default();
        hashes.retain(|known| *known != hash);
        hashes.push(hash);
        let extra = hashes.len().saturating_sub(MOST_KEPT);
        hashes.drain(..extra);
    }
}

pub fn read(home: &Path, repo: &RepoId) -> History {
    read_file(home, repo).unwrap_or_else(|| started_with_the_record(home, repo))
}

pub fn copy(home: &Path, repo: &RepoId, hash: &str) -> Option<Vec<u8>> {
    fs::read(copies_folder(home, repo).join(hash))
        .ok()
        .filter(|bytes| digest::bytes_hash(bytes) == hash)
}

pub fn add(home: &Path, repo: &RepoId, files: &[ConfigFile]) -> io::Result<()> {
    let mut history = match read_file(home, repo) {
        Some(history) => history,
        None => {
            copy_what_the_record_holds(home, repo)?;
            started_with_the_record(home, repo)
        }
    };
    for file in files {
        if let Content::Text(bytes) = &file.content {
            write_copy(home, repo, bytes)?;
        }
        history.add(&file.path, digest::content_hash(&file.content));
    }
    let text = serde_saphyr::to_string(&history).map_err(io::Error::other)?;
    let folder = repo_folder(home, repo);
    record::create_folder(&folder)?;
    atomic::replace_file(&folder.join(HISTORY_FILE), text.as_bytes())?;
    remove_old_copies(home, repo, &history)
}

fn read_file(home: &Path, repo: &RepoId) -> Option<History> {
    let path = repo_folder(home, repo).join(HISTORY_FILE);
    let text = fs::read_to_string(&path).ok()?;
    yaml::parse(&path, &text)
        .inspect_err(|error| tracing::warn!(?error, "can't read the config trusted before"))
        .ok()
}

fn started_with_the_record(home: &Path, repo: &RepoId) -> History {
    let mut history = History::default();
    for (path, hash) in record::read(home, repo).into_iter().flat_map(|it| it.files) {
        history.add(&path, hash);
    }
    history
}

fn copy_what_the_record_holds(home: &Path, repo: &RepoId) -> io::Result<()> {
    let trusted = record::read(home, repo).into_iter().flat_map(|it| it.files);
    for (path, hash) in trusted {
        if let Some(bytes) = record::trusted_copy(home, repo, &path)
            && digest::bytes_hash(&bytes) == hash
        {
            write_copy(home, repo, &bytes)?;
        }
    }
    Ok(())
}

fn write_copy(home: &Path, repo: &RepoId, bytes: &[u8]) -> io::Result<()> {
    let hash = digest::bytes_hash(bytes);
    if copy(home, repo, &hash).is_some() {
        return Ok(());
    }
    record::write_copy(&copies_folder(home, repo), &hash, bytes)
}

fn remove_old_copies(home: &Path, repo: &RepoId, history: &History) -> io::Result<()> {
    let Ok(copies) = fs::read_dir(copies_folder(home, repo)) else {
        return Ok(());
    };
    let kept: BTreeSet<&str> = history
        .files
        .values()
        .flatten()
        .map(String::as_str)
        .collect();
    for copy in copies.flatten() {
        let is_kept = copy
            .file_name()
            .to_str()
            .is_some_and(|name| kept.contains(name));
        if !is_kept {
            fs::remove_file(copy.path())?;
        }
    }
    Ok(())
}

fn copies_folder(home: &Path, repo: &RepoId) -> PathBuf {
    repo_folder(home, repo).join(COPIES_FOLDER)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOOK: &str = ".claude/hooks/format.sh";

    fn repo() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    fn hook(text: &str) -> ConfigFile {
        ConfigFile {
            path: HOOK.to_string(),
            content: Content::Text(text.as_bytes().to_vec()),
            agents: Vec::new(),
        }
    }

    fn hash(text: &str) -> String {
        digest::bytes_hash(text.as_bytes())
    }

    #[test]
    fn keeps_what_you_trusted_when_the_repo_moves_on() {
        let home = tempfile::tempdir().unwrap();
        record::write(home.path(), &repo(), &[hook("make fmt")]).unwrap();
        record::write(home.path(), &repo(), &[hook("make lint")]).unwrap();
        let history = read(home.path(), &repo());
        assert!(history.has(HOOK, &hash("make fmt")));
        assert!(history.has(HOOK, &hash("make lint")));
        assert_eq!(
            copy(home.path(), &repo(), &hash("make fmt")).unwrap(),
            b"make fmt"
        );
    }

    #[test]
    fn starts_with_what_the_record_holds() {
        let home = tempfile::tempdir().unwrap();
        record::write(home.path(), &repo(), &[hook("make fmt")]).unwrap();
        let folder = repo_folder(home.path(), &repo());
        fs::remove_file(folder.join(HISTORY_FILE)).unwrap();
        fs::remove_dir_all(folder.join(COPIES_FOLDER)).unwrap();
        assert!(read(home.path(), &repo()).has(HOOK, &hash("make fmt")));

        add(home.path(), &repo(), &[hook("make lint")]).unwrap();
        assert!(read(home.path(), &repo()).has(HOOK, &hash("make fmt")));
        assert!(copy(home.path(), &repo(), &hash("make fmt")).is_some());
    }

    #[test]
    fn keeps_the_last_twenty_of_each_path_and_their_copies() {
        let home = tempfile::tempdir().unwrap();
        for number in 0..=MOST_KEPT {
            add(home.path(), &repo(), &[hook(&format!("make {number}"))]).unwrap();
        }
        let history = read(home.path(), &repo());
        assert!(!history.has(HOOK, &hash("make 0")));
        assert!(history.has(HOOK, &hash("make 1")));
        assert!(history.has(HOOK, &hash("make 20")));
        assert!(copy(home.path(), &repo(), &hash("make 0")).is_none());
        let copies = copies_folder(home.path(), &repo());
        assert_eq!(fs::read_dir(copies).unwrap().count(), MOST_KEPT);
    }

    #[test]
    fn a_hash_counts_only_at_its_own_path() {
        let home = tempfile::tempdir().unwrap();
        add(home.path(), &repo(), &[hook("make fmt")]).unwrap();
        let history = read(home.path(), &repo());
        assert!(!history.has(".claude/settings.json", &hash("make fmt")));
    }
}
