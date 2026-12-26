use std::ffi::{OsStr, OsString};
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use tako_platform::files::{
    Folder, Found, Mode, copy_permissions, copy_times, permissions_of, write_out,
};

use crate::error::without_code;

const PART: usize = 128 * 1024;
const NEW_FILE: Mode = 0o600;
pub const NEW_FOLDER: Mode = 0o700;

enum Entry {
    File(File),
    Link(PathBuf),
    Folder,
    NotCopied,
    Gone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Copied {
    Whole,
    MaybeInPart,
}

pub fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let mut folders = Vec::new();
    let mut to_copy = vec![PathBuf::new()];
    while let Some(inside) = to_copy.pop() {
        let source = open(from, &inside)?;
        let target = open(to, &inside)?;
        for name in names(from, &inside)? {
            let path = inside.join(&name);
            let copied = copy_entry(&source, &target, &name);
            if copied.map_err(|error| about(&path, &error))? {
                to_copy.push(path);
            }
        }
        folders.push(inside);
    }
    for inside in folders.iter().rev().filter(|inside| !is_the_top(inside)) {
        let source = open(from, inside)?;
        let target = open(to, inside)?;
        source
            .copy_permissions_to(&target)
            .and_then(|()| target.write_out())
            .map_err(|error| about(inside, &error))?;
    }
    open(to, Path::new(""))?.flush_the_disk()
}

fn copy_entry(source: &Folder, target: &Folder, name: &OsStr) -> io::Result<bool> {
    match entry(source, name)? {
        Entry::File(file) => copy_file(&file, target, name)?,
        Entry::Link(place) => target.create_link(name, &place)?,
        Entry::Folder => {
            target.create_folder_with(name, NEW_FOLDER)?;
            return Ok(true);
        }
        Entry::NotCopied => {
            return Err(io::Error::other("it isn't a file, a folder, or a link"));
        }
        Entry::Gone => return Err(io::ErrorKind::NotFound.into()),
    }
    Ok(false)
}

fn copy_file(file: &File, target: &Folder, name: &OsStr) -> io::Result<()> {
    let new = target.create_file_with(name, NEW_FILE)?;
    io::copy(&mut &*file, &mut &new)?;
    copy_permissions(file, &new)?;
    copy_times(file, &new)?;
    write_out(&new)?;
    if has_permissions_of(&file.metadata()?, &new.metadata()?) {
        Ok(())
    } else {
        Err(io::Error::other("this disk can't keep its permissions"))
    }
}

pub fn is_the_same(from: &Path, to: &Path) -> io::Result<bool> {
    let mut to_compare = vec![PathBuf::new()];
    while let Some(inside) = to_compare.pop() {
        let (one, other) = (open(from, &inside)?, open(to, &inside)?);
        let names_inside = names(from, &inside)?;
        if names_inside != names(to, &inside)? {
            return Ok(false);
        }
        let has_its_permissions = has_permissions_of(&one.metadata()?, &other.metadata()?);
        if !is_the_top(&inside) && !has_its_permissions {
            return Ok(false);
        }
        for name in names_inside {
            match (entry(&one, &name)?, entry(&other, &name)?) {
                (Entry::File(one), Entry::File(other)) => {
                    let has_its_permissions =
                        has_permissions_of(&one.metadata()?, &other.metadata()?);
                    if !has_its_permissions || !holds_the_same(&one, &other, Copied::Whole)? {
                        return Ok(false);
                    }
                }
                (Entry::Link(one), Entry::Link(other)) if one == other => {}
                (Entry::Folder, Entry::Folder) => to_compare.push(inside.join(name)),
                _ => return Ok(false),
            }
        }
    }
    Ok(true)
}

pub fn delete_what_is_also_in(kept: &Path, to_delete: &Path, copied: Copied) -> io::Result<()> {
    let mut folders = Vec::new();
    let mut to_empty = vec![PathBuf::new()];
    while let Some(inside) = to_empty.pop() {
        let (Ok(source), Ok(target)) = (open(kept, &inside), open(to_delete, &inside)) else {
            continue;
        };
        if permissions_of(&target.metadata()?) & u32::from(NEW_FOLDER) != u32::from(NEW_FOLDER) {
            target.set_mode(NEW_FOLDER)?;
        }
        for name in names(to_delete, &inside)? {
            match (entry(&target, &name), entry(&source, &name)) {
                (Ok(Entry::Folder), Ok(Entry::Folder)) => to_empty.push(inside.join(name)),
                (Ok(Entry::Link(one)), Ok(Entry::Link(other))) if one == other => {
                    target.remove(&name)?;
                }
                (Ok(Entry::File(one)), Ok(Entry::File(other)))
                    if holds_the_same(&one, &other, copied)? =>
                {
                    target.remove(&name)?;
                }
                _ => {}
            }
        }
        folders.push(inside);
    }
    for inside in folders.iter().rev().filter(|inside| !is_the_top(inside)) {
        remove_if_empty(to_delete, inside);
    }
    Ok(())
}

fn remove_if_empty(root: &Path, inside: &Path) {
    let parent = inside.parent().unwrap_or(Path::new(""));
    if let (Ok(parent), Some(name)) = (open(root, parent), inside.file_name()) {
        let _ = parent.remove_empty_folder(name);
    }
}

fn has_permissions_of(one: &Metadata, other: &Metadata) -> bool {
    permissions_of(one) == permissions_of(other)
}

fn holds_the_same(one: &File, other: &File, copied: Copied) -> io::Result<bool> {
    let (length, whole) = (one.metadata()?.len(), other.metadata()?.len());
    let can_be_the_same = match copied {
        Copied::Whole => length == whole,
        Copied::MaybeInPart => length <= whole,
    };
    if !can_be_the_same {
        return Ok(false);
    }
    let (mut one, mut other) = (one.take(length), other.take(length));
    let (mut part, mut other_part) = (vec![0; PART], vec![0; PART]);
    loop {
        let read = fill(&mut one, &mut part)?;
        if read != fill(&mut other, &mut other_part)? || part[..read] != other_part[..read] {
            return Ok(false);
        }
        if read == 0 {
            return Ok(true);
        }
    }
}

fn fill(file: &mut impl Read, part: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < part.len() {
        match file.read(&mut part[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

fn entry(folder: &Folder, name: &OsStr) -> io::Result<Entry> {
    Ok(match folder.find(name)? {
        Found::Nothing => Entry::Gone,
        Found::File(file) => Entry::File(file),
        Found::Link(place) => Entry::Link(place),
        Found::Other => folder
            .open_folder(name)
            .map_or(Entry::NotCopied, |_| Entry::Folder),
    })
}

fn open(root: &Path, inside: &Path) -> io::Result<Folder> {
    Folder::open(&path_of(root, inside)).map_err(|error| about(inside, &error))
}

pub fn names_nothing(folder: &Path) -> io::Result<bool> {
    Ok(fs::read_dir(folder)?.next().is_none())
}

fn names(root: &Path, inside: &Path) -> io::Result<Vec<OsString>> {
    let entries = fs::read_dir(path_of(root, inside))?;
    let mut names = entries
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<io::Result<Vec<OsString>>>()?;
    names.sort();
    Ok(names)
}

fn path_of(root: &Path, inside: &Path) -> PathBuf {
    if is_the_top(inside) {
        root.to_path_buf()
    } else {
        root.join(inside)
    }
}

fn is_the_top(inside: &Path) -> bool {
    inside.as_os_str().is_empty()
}

fn about(path: &Path, error: &io::Error) -> io::Error {
    if is_the_top(path) {
        return io::Error::other(without_code(error));
    }
    io::Error::other(format!("{}: {}", path.display(), without_code(error)))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    fn two_copies() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let real = fs::canonicalize(root.path()).unwrap();
        let (one, other) = (real.join("one"), real.join("other"));
        for folder in [&one, &other] {
            fs::create_dir_all(folder.join("src")).unwrap();
            fs::write(folder.join("src/a.txt"), "a").unwrap();
            symlink("src", folder.join("link")).unwrap();
        }
        (root, one, other)
    }

    #[test]
    fn any_difference_is_seen() {
        let changes: [fn(&Path); 7] = [
            |folder| fs::write(folder.join("src/a.txt"), "b").unwrap(),
            |folder| fs::write(folder.join("src/a.txt"), "ab").unwrap(),
            |folder| fs::write(folder.join("src/b.txt"), "").unwrap(),
            |folder| fs::remove_file(folder.join("src/a.txt")).unwrap(),
            |folder| {
                let mode = fs::Permissions::from_mode(0o755);
                fs::set_permissions(folder.join("src/a.txt"), mode).unwrap();
            },
            |folder| {
                fs::remove_file(folder.join("link")).unwrap();
                symlink("elsewhere", folder.join("link")).unwrap();
            },
            |folder| {
                fs::remove_file(folder.join("link")).unwrap();
                fs::create_dir(folder.join("link")).unwrap();
            },
        ];
        for change in changes {
            let (_root, one, other) = two_copies();
            assert!(is_the_same(&one, &other).unwrap());
            change(&other);
            assert!(!is_the_same(&one, &other).unwrap());
            assert!(!is_the_same(&other, &one).unwrap());
        }
    }

    #[test]
    fn a_large_file_is_compared_to_its_end() {
        let (_root, one, other) = two_copies();
        let mut bytes = vec![7; PART * 2 + 1];
        fs::write(one.join("large"), &bytes).unwrap();
        bytes[PART * 2] = 8;
        fs::write(other.join("large"), &bytes).unwrap();
        assert!(!is_the_same(&one, &other).unwrap());
        delete_what_is_also_in(&one, &other, Copied::Whole).unwrap();
        assert!(other.join("large").exists());
        assert!(!other.join("src").exists());
    }

    #[test]
    fn nothing_is_deleted_through_a_link() {
        let (_root, one, other) = two_copies();
        fs::rename(other.join("src"), other.join("moved")).unwrap();
        symlink("moved", other.join("src")).unwrap();
        delete_what_is_also_in(&one, &other, Copied::Whole).unwrap();
        assert!(other.join("moved/a.txt").exists());
    }
}
