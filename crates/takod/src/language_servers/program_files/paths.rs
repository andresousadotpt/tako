use std::fs;
use std::path::{Component, Path, PathBuf};

pub fn real_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn without_dots(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                plain.pop();
            }
            Component::CurDir => {}
            part => plain.push(part),
        }
    }
    plain
}

pub fn real_place(path: &Path) -> Option<PathBuf> {
    let mut there = path;
    while let Some(parent) = there.parent() {
        if there.exists() {
            break;
        }
        if there.is_symlink() {
            return None;
        }
        there = parent;
    }
    let missing = path.strip_prefix(there).unwrap_or(Path::new(""));
    Some(without_dots(&real_path(there).join(missing)))
}
