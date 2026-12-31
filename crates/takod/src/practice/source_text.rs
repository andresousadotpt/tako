use std::path::{Path, PathBuf};

use tako_protocol::storage::RepoId;

use super::item::Item;
use super::source_lines::SourceLines;
use super::what_changed::what_changed;
use crate::daemon::Daemon;
use crate::git::{Git, commit, objects};

const MOST_BYTES: u64 = 1_000_000;

pub struct Code {
    git: Git,
    folder: PathBuf,
    source: SourceLines,
}

impl Code {
    pub async fn of(daemon: &Daemon, repo: Option<&RepoId>, item: &Item) -> Option<Code> {
        let source = item.head.source.lines()?.clone();
        let repos = daemon.list_repos().repos;
        let listed = repos
            .into_iter()
            .find(|listed| Some(&listed.repo) == repo)?;
        let folder = listed.folders.into_iter().find(|folder| folder.is_dir())?;
        Some(Code {
            git: daemon.git().await,
            folder,
            source,
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn path(&self) -> PathBuf {
        self.path_in(&self.folder)
    }

    pub fn path_in(&self, folder: &Path) -> PathBuf {
        folder.join(&self.source.path)
    }

    pub fn lines(&self) -> Option<String> {
        let (file, source) = self.file()?;
        source.lines.in_text(&file)
    }

    pub fn file(&self) -> Option<(String, SourceLines)> {
        let mut source = self.source.clone();
        let file = match &source.commit {
            Some(commit) => self.at(commit)?,
            None => {
                let file = read_file(&self.folder.join(&source.path))?;
                source.lines = source.find_in(&file)?;
                file
            }
        };
        Some((file, source))
    }

    pub fn what_changed(&self) -> Option<String> {
        let old = self.at(self.source.commit.as_deref()?)?;
        let head = commit::head(&self.git, &self.folder).ok()?;
        let new = self.at(&head).unwrap_or_default();
        let diff = what_changed(&old, self.source.lines, &new);
        (!diff.is_empty()).then_some(diff)
    }

    fn at(&self, commit: &str) -> Option<String> {
        let path = &self.source.path;
        let size = objects::size(&self.git, &self.folder, commit, path).ok()?;
        if size > MOST_BYTES {
            return None;
        }
        let bytes = objects::content(&self.git, &self.folder, commit, path).ok()?;
        String::from_utf8(bytes).ok()
    }
}

fn read_file(path: &Path) -> Option<String> {
    let is_small = std::fs::metadata(path).is_ok_and(|own| own.len() <= MOST_BYTES);
    is_small.then(|| std::fs::read_to_string(path).ok())?
}
