use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::git::fields;
use crate::git::{Git, GitError};

const LIST: [&str; 5] = ["ls-tree", "-r", "-l", "-z", "--full-tree"];

const COMPARE: [&str; 4] = ["diff-tree", "-r", "-z", "--name-only"];

pub type Paths = BTreeSet<PathBuf>;

pub fn changed_paths(git: &Git, folder: &Path, from: &str, to: &str) -> Result<Paths, GitError> {
    if from == to {
        return Ok(Paths::new());
    }
    let printed = git.read(folder, &[&COMPARE[..], &[from, to]].concat())?;
    let paths = printed.split(|byte| *byte == 0);
    let paths = paths.filter(|path| !path.is_empty());
    Ok(paths
        .map(|path| PathBuf::from(OsStr::from_bytes(path)))
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Program,
    Link,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    pub id: String,
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tree {
    entries: BTreeMap<PathBuf, Entry>,
}

impl Tree {
    pub fn read(git: &Git, folder: &Path, commit: &str) -> Result<Tree, GitError> {
        let args = [&LIST[..], &[commit]].concat();
        let printed = git.read(folder, &args)?;
        let lines = printed.split(|byte| *byte == 0);
        let entries = lines.filter(|line| !line.is_empty()).map(parse);
        let entries: Option<Vec<_>> = entries.collect();
        let entries = entries.ok_or_else(|| fields::unreadable(&args))?;
        Ok(Tree {
            entries: entries.into_iter().flatten().collect(),
        })
    }

    pub fn get(&self, path: &Path) -> Option<&Entry> {
        self.entries.get(path)
    }

    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.entries.keys().map(PathBuf::as_path)
    }

    pub fn other_paths(&self, other: &Tree) -> Paths {
        let both = self.entries.keys().chain(other.entries.keys());
        both.filter(|path| self.get(path) != other.get(path))
            .cloned()
            .collect()
    }
}

fn parse(line: &[u8]) -> Option<Option<(PathBuf, Entry)>> {
    let tab = line.iter().position(|byte| *byte == b'\t')?;
    let (about, path) = line.split_at(tab);
    let about = std::str::from_utf8(about).ok()?;
    let columns: Vec<&str> = about.split_ascii_whitespace().collect();
    let [mode, _, id, size] = columns.as_slice() else {
        return None;
    };
    let kind = match *mode {
        "100644" | "100664" => Kind::File,
        "100755" => Kind::Program,
        "120000" => Kind::Link,
        _ => return Some(None),
    };
    let entry = Entry {
        kind,
        id: (*id).to_string(),
        size: size.parse().ok()?,
    };
    Some(Some((PathBuf::from(OsStr::from_bytes(&path[1..])), entry)))
}
