use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::storage::RepoId;

use super::digest::{self, Hashes};
use super::files::{ConfigFile, Content};
use super::history;
use crate::atomic::{self, NEW_FILE_MODE};
use crate::layout::FOLDER_MODE;
use crate::timestamp;
use crate::yaml;

pub const REPOS_FOLDER: &str = "repos";
pub const TRUST_FILE: &str = "trust.yaml";
pub const TRUSTED_FOLDER: &str = "trusted";
const NEW_TRUSTED_FOLDER: &str = "trusted.new";
const OLD_TRUSTED_FOLDER: &str = "trusted.old";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustRecord {
    pub trusted: String,
    pub digest: String,
    pub files: Hashes,
}

pub fn repo_folder(home: &Path, repo: &RepoId) -> PathBuf {
    home.join(REPOS_FOLDER).join(&repo.0)
}

pub fn read(home: &Path, repo: &RepoId) -> Option<TrustRecord> {
    let path = repo_folder(home, repo).join(TRUST_FILE);
    let text = fs::read_to_string(&path).ok()?;
    yaml::parse(&path, &text)
        .inspect_err(|error| tracing::warn!(?error, "can't read a trust record"))
        .ok()
}

pub fn trusted_copy(home: &Path, repo: &RepoId, path: &str) -> Option<Vec<u8>> {
    fs::read(repo_folder(home, repo).join(TRUSTED_FOLDER).join(path)).ok()
}

pub fn write(home: &Path, repo: &RepoId, files: &[ConfigFile]) -> io::Result<()> {
    let folder = repo_folder(home, repo);
    create_folder(&folder)?;
    history::add(home, repo, files)?;
    replace_copies(&folder, files)?;
    let hashes = digest::hashes(files);
    let record = TrustRecord {
        trusted: timestamp::now_in_seconds(),
        digest: digest::digest(&hashes),
        files: hashes,
    };
    write_record(&folder, &record)
}

pub fn record_own_write(
    home: &Path,
    repo: &RepoId,
    path: &str,
    before: Option<&[u8]>,
    after: &[u8],
) -> io::Result<bool> {
    let Some(mut record) = read(home, repo) else {
        return Ok(false);
    };
    let trusted_before = record.files.get(path).map(String::as_str);
    let before = before.map(digest::bytes_hash);
    if trusted_before != before.as_deref() {
        return Ok(false);
    }
    let written = ConfigFile {
        path: path.to_string(),
        content: Content::Text(after.to_vec()),
        agents: Vec::new(),
    };
    history::add(home, repo, &[written])?;
    let folder = repo_folder(home, repo);
    write_copy(&folder.join(TRUSTED_FOLDER), path, after)?;
    record
        .files
        .insert(path.to_string(), digest::bytes_hash(after));
    record.digest = digest::digest(&record.files);
    write_record(&folder, &record)?;
    Ok(true)
}

pub fn record_own_removal(
    home: &Path,
    repo: &RepoId,
    path: &str,
    before: &[u8],
) -> io::Result<bool> {
    let Some(mut record) = read(home, repo) else {
        return Ok(false);
    };
    if record.files.get(path) != Some(&digest::bytes_hash(before)) {
        return Ok(false);
    }
    record.files.remove(path);
    record.digest = digest::digest(&record.files);
    let folder = repo_folder(home, repo);
    write_record(&folder, &record)?;
    remove_file(&folder.join(TRUSTED_FOLDER).join(path))?;
    Ok(true)
}

fn write_record(folder: &Path, record: &TrustRecord) -> io::Result<()> {
    let text = serde_saphyr::to_string(record).map_err(io::Error::other)?;
    atomic::replace_file(&folder.join(TRUST_FILE), text.as_bytes())
}

fn replace_copies(folder: &Path, files: &[ConfigFile]) -> io::Result<()> {
    let new = folder.join(NEW_TRUSTED_FOLDER);
    let old = folder.join(OLD_TRUSTED_FOLDER);
    let current = folder.join(TRUSTED_FOLDER);
    remove_folder(&new)?;
    remove_folder(&old)?;
    create_folder(&new)?;
    for file in files {
        if let Content::Text(bytes) = &file.content {
            write_copy(&new, &file.path, bytes)?;
        }
    }
    if current.exists() {
        fs::rename(&current, &old)?;
    }
    fs::rename(&new, &current)?;
    remove_folder(&old)
}

pub(super) fn write_copy(copies: &Path, path: &str, bytes: &[u8]) -> io::Result<()> {
    let target = copies.join(path);
    if let Some(parent) = target.parent() {
        create_folder(parent)?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(NEW_FILE_MODE)
        .open(&target)?;
    file.write_all(bytes)
}

pub fn create_folder(path: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(path)
}

fn remove_folder(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    fn text_file(path: &str, text: &str) -> ConfigFile {
        ConfigFile {
            path: path.to_string(),
            content: Content::Text(text.as_bytes().to_vec()),
            agents: Vec::new(),
        }
    }

    #[test]
    fn writes_the_hashes_the_digest_and_a_copy_of_each_file() {
        let home = tempfile::tempdir().unwrap();
        let files = [
            text_file(".agents/mcp.json", "{}"),
            text_file(".tako/bots/triage.md", "---\nname: triage\n---\n"),
        ];
        write(home.path(), &repo(), &files).unwrap();
        let record = read(home.path(), &repo()).unwrap();
        assert_eq!(record.digest, digest::digest(&digest::hashes(&files)));
        assert_eq!(record.files[".agents/mcp.json"], digest::bytes_hash(b"{}"));
        assert_eq!(
            trusted_copy(home.path(), &repo(), ".tako/bots/triage.md").unwrap(),
            b"---\nname: triage\n---\n"
        );
        assert!(
            home.path()
                .join("repos/github.com/acme/api/trust.yaml")
                .exists()
        );
    }

    #[test]
    fn a_new_trust_drops_copies_of_files_that_are_gone() {
        let home = tempfile::tempdir().unwrap();
        write(home.path(), &repo(), &[text_file(".tako/old.yaml", "a")]).unwrap();
        write(home.path(), &repo(), &[text_file(".tako/new.yaml", "b")]).unwrap();
        assert!(trusted_copy(home.path(), &repo(), ".tako/old.yaml").is_none());
        assert!(trusted_copy(home.path(), &repo(), ".tako/new.yaml").is_some());
    }

    #[test]
    fn an_own_write_to_a_trusted_file_updates_the_record() {
        let home = tempfile::tempdir().unwrap();
        let before = "allow: []\n";
        let after = "allow: [\"run(cargo fmt *)\"]\n";
        let rules = ".tako/permissions.yaml";
        write(home.path(), &repo(), &[text_file(rules, before)]).unwrap();
        let updated = record_own_write(
            home.path(),
            &repo(),
            rules,
            Some(before.as_bytes()),
            after.as_bytes(),
        )
        .unwrap();
        assert!(updated);
        let record = read(home.path(), &repo()).unwrap();
        let expected = digest::hashes(&[text_file(rules, after)]);
        assert_eq!(record.digest, digest::digest(&expected));
        assert_eq!(
            trusted_copy(home.path(), &repo(), rules).unwrap(),
            after.as_bytes()
        );
    }

    #[test]
    fn an_own_write_to_a_new_file_updates_the_record() {
        let home = tempfile::tempdir().unwrap();
        write(home.path(), &repo(), &[text_file(".agents/mcp.json", "{}")]).unwrap();
        let rules = ".tako/permissions.yaml";
        let updated = record_own_write(home.path(), &repo(), rules, None, b"allow: []\n").unwrap();
        assert!(updated);
        assert!(
            read(home.path(), &repo())
                .unwrap()
                .files
                .contains_key(rules)
        );
    }

    #[test]
    fn an_own_write_leaves_the_record_when_the_file_had_changes_you_didnt_trust() {
        let home = tempfile::tempdir().unwrap();
        let rules = ".tako/permissions.yaml";
        write(home.path(), &repo(), &[text_file(rules, "allow: []\n")]).unwrap();
        let before = read(home.path(), &repo()).unwrap();
        let updated = record_own_write(
            home.path(),
            &repo(),
            rules,
            Some(b"allow: [\"run(curl *)\"]\n"),
            b"allow: [\"run(curl *)\", \"run(cargo fmt *)\"]\n",
        )
        .unwrap();
        assert!(!updated);
        assert_eq!(read(home.path(), &repo()).unwrap(), before);
    }

    #[test]
    fn an_own_write_in_a_repo_you_never_trusted_changes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let updated =
            record_own_write(home.path(), &repo(), ".tako/permissions.yaml", None, b"x").unwrap();
        assert!(!updated);
        assert!(read(home.path(), &repo()).is_none());
    }

    #[test]
    fn an_own_removal_keeps_the_rest_trusted() {
        let home = tempfile::tempdir().unwrap();
        let backup = ".tako/schedules/backup.yaml";
        let rules = text_file(".tako/permissions.yaml", "allow: []\n");
        write(
            home.path(),
            &repo(),
            &[text_file(backup, "a"), rules.clone()],
        )
        .unwrap();
        assert!(!record_own_removal(home.path(), &repo(), backup, b"other").unwrap());
        assert!(record_own_removal(home.path(), &repo(), backup, b"a").unwrap());
        let record = read(home.path(), &repo()).unwrap();
        assert_eq!(record.digest, digest::digest(&digest::hashes(&[rules])));
        assert!(trusted_copy(home.path(), &repo(), backup).is_none());
    }
}
