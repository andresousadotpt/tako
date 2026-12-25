use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use tako_protocol::storage::RepoId;
use tako_protocol::worktree::{ChangedFile, FileStatus};

use super::{Change, StoryFile};

pub fn changed(path: &str) -> ChangedFile {
    ChangedFile {
        path: path.to_string(),
        old_path: None,
        status: FileStatus::Modified,
        added: 1,
        removed: 0,
        uncommitted: false,
        revision: 1,
    }
}

pub fn renamed(old_path: &str, path: &str) -> ChangedFile {
    ChangedFile {
        old_path: Some(old_path.to_string()),
        status: FileStatus::Renamed,
        ..changed(path)
    }
}

pub fn change(repo: &str, files: &[&str]) -> Change {
    Change {
        repo: RepoId(repo.to_string()),
        worktree: PathBuf::from(format!("/worktrees/{repo}")),
        files: files.iter().map(|path| changed(path)).collect(),
        generated: BTreeSet::new(),
        users: BTreeMap::new(),
        story_file: None,
        title: None,
    }
}

pub fn story_file(yaml: &str) -> StoryFile {
    StoryFile::parse(Path::new("story.yaml"), yaml.as_bytes(), &[] as &[&str]).unwrap()
}
