use std::fs::{self, DirEntry};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use tako_protocol::storage::RepoId;
use tako_protocol::trust::DiffLine;

use super::{Content, Found};
use crate::atomic::{PreparedFile, prepare_file};
use crate::trust::diff::{line_diff, unchanged};
use crate::trust::digest::bytes_hash;
use crate::trust::record::{create_folder, repo_folder};

const ACCEPTED_FOLDER: &str = "program_files";

#[derive(Debug, Clone)]
pub struct Accepted {
    folder: PathBuf,
}

#[derive(Debug, Default)]
#[must_use = "takod accepts the new versions only when you call accept"]
pub struct NewVersions {
    copies: Vec<PreparedFile>,
}

impl NewVersions {
    pub fn accept(self) -> io::Result<()> {
        self.copies
            .into_iter()
            .try_for_each(PreparedFile::put_in_place)
    }
}

impl Accepted {
    pub fn of(home: &Path, repo: &RepoId) -> Accepted {
        Accepted {
            folder: repo_folder(home, repo).join(ACCEPTED_FOLDER),
        }
    }

    pub fn first_not_accepted(&self, found: &Found) -> Option<String> {
        found
            .files
            .iter()
            .find(|(path, content)| !self.has(path, content))
            .map(|(path, _)| path.clone())
    }

    pub fn how_many(&self, found: &Found) -> u32 {
        let files = found.files.iter();
        files
            .filter(|(path, content)| self.has(path, content))
            .count() as u32
    }

    fn has(&self, path: &str, content: &Content) -> bool {
        match content {
            Content::Text(text) => self.copy(path, text).is_file(),
            Content::Problem(_) => false,
        }
    }

    fn copy(&self, path: &str, text: &str) -> PathBuf {
        self.versions(path).join(bytes_hash(text.as_bytes()))
    }

    fn versions(&self, path: &str) -> PathBuf {
        self.folder.join(bytes_hash(path.as_bytes()))
    }

    pub fn prepare(&self, found: &Found) -> io::Result<NewVersions> {
        let mut copies = Vec::new();
        for (path, content) in &found.files {
            if let Content::Text(text) = content {
                create_folder(&self.versions(path))?;
                copies.push(prepare_file(&self.copy(path, text), text.as_bytes())?);
            }
        }
        Ok(NewVersions { copies })
    }

    pub fn diff(&self, path: &str, text: &str) -> Vec<DiffLine> {
        if self.copy(path, text).is_file() {
            return unchanged(text);
        }
        let before = self.accepted_last(path).unwrap_or_default();
        line_diff(&before, text)
    }

    fn accepted_last(&self, path: &str) -> Option<String> {
        let newest = fs::read_dir(self.versions(path))
            .ok()?
            .flatten()
            .max_by_key(written_at)?;
        fs::read_to_string(newest.path()).ok()
    }
}

fn written_at(copy: &DirEntry) -> Option<SystemTime> {
    copy.metadata().ok()?.modified().ok()
}

#[cfg(test)]
mod tests {
    use tako_protocol::trust::LineChange;

    use super::*;

    const PATH: &str = "rust-toolchain.toml";

    fn accepted(home: &Path) -> Accepted {
        Accepted::of(home, &RepoId("git.example.com/acme/api".to_string()))
    }

    fn found(path: &str, content: Content) -> Found {
        let mut found = Found::default();
        found.files.insert(path.to_string(), content);
        found
    }

    fn with_text(text: &str) -> Found {
        found(PATH, Content::Text(text.to_string()))
    }

    fn accept(accepted: &Accepted, found: &Found) {
        accepted.prepare(found).unwrap().accept().unwrap();
    }

    #[test]
    fn a_version_counts_only_after_accept() {
        let home = tempfile::tempdir().unwrap();
        let accepted = accepted(home.path());
        drop(accepted.prepare(&with_text("1.92")).unwrap());
        assert!(accepted.first_not_accepted(&with_text("1.92")).is_some());
        accept(&accepted, &with_text("1.92"));
        assert_eq!(accepted.first_not_accepted(&with_text("1.92")), None);
    }

    #[test]
    fn every_version_you_accepted_stays_accepted() {
        let home = tempfile::tempdir().unwrap();
        let accepted = accepted(home.path());
        assert_eq!(
            accepted.first_not_accepted(&with_text("1.92")),
            Some(PATH.to_string())
        );
        accept(&accepted, &with_text("1.92"));
        accept(&accepted, &with_text("1.93"));
        assert_eq!(accepted.first_not_accepted(&with_text("1.92")), None);
        assert_eq!(accepted.first_not_accepted(&with_text("1.93")), None);
        assert!(accepted.first_not_accepted(&with_text("1.94")).is_some());
    }

    #[test]
    fn the_same_text_at_another_path_needs_its_own_answer() {
        let home = tempfile::tempdir().unwrap();
        let accepted = accepted(home.path());
        accept(&accepted, &with_text("1.92"));
        let elsewhere = found("native/rust-toolchain", Content::Text("1.92".to_string()));
        assert!(accepted.first_not_accepted(&elsewhere).is_some());
    }

    #[test]
    fn a_file_with_a_problem_is_never_accepted() {
        let home = tempfile::tempdir().unwrap();
        let accepted = accepted(home.path());
        let broken = found(PATH, Content::Problem("Permission denied".into()));
        accept(&accepted, &broken);
        assert!(accepted.first_not_accepted(&broken).is_some());
    }

    #[test]
    fn a_diff_compares_with_the_version_you_accepted_last() {
        let home = tempfile::tempdir().unwrap();
        let accepted = accepted(home.path());
        let changes = |text: &str| -> Vec<(LineChange, String)> {
            accepted
                .diff(PATH, text)
                .into_iter()
                .map(|line| (line.change, line.text))
                .collect()
        };
        assert_eq!(changes("a\n"), [(LineChange::Added, "a".to_string())]);
        accept(&accepted, &with_text("a\n"));
        accept(&accepted, &with_text("b\n"));
        assert_eq!(
            changes("c\n"),
            [
                (LineChange::Removed, "b".to_string()),
                (LineChange::Added, "c".to_string())
            ]
        );
        assert_eq!(changes("a\n"), [(LineChange::Same, "a".to_string())]);
    }
}
