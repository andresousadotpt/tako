use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::CantSave;
use super::listing::Listing;
use crate::git::{CHECKOUT_LIMIT, Git, GitError};

const LIST: [&str; 2] = ["ls-files", "-z"];
const REMOVE: [&str; 4] = ["update-index", "--force-remove", "-z", "--stdin"];
const ADD: [&str; 6] = [
    "update-index",
    "--add",
    "--remove",
    "--replace",
    "-z",
    "--stdin",
];

pub fn update(git: &Git, folder: &Path, listing: &mut Listing) -> Result<(), CantSave> {
    let not_listed = saved_but_not_listed(git, folder, listing)?;
    if !not_listed.is_empty() {
        let gone = add_those_still_there(not_listed, folder, listing)?;
        git.write_input(folder, &REMOVE, &joined(&gone), CHECKOUT_LIMIT)?;
    }
    git.write_input(folder, &ADD, &joined(&listing.copied), CHECKOUT_LIMIT)?;
    Ok(())
}

fn saved_but_not_listed(
    git: &Git,
    folder: &Path,
    listing: &Listing,
) -> Result<Vec<PathBuf>, GitError> {
    let copied: HashSet<&Path> = listing.copied.iter().map(PathBuf::as_path).collect();
    let left_out = listing.left_out.iter();
    let left_out: HashSet<&Path> = left_out.map(|one| one.path.as_path()).collect();
    let is_listed =
        |path: &Path| copied.contains(path) || path.ancestors().any(|part| left_out.contains(part));
    let printed = git.read(folder, &LIST)?;
    Ok(printed
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| Path::new(OsStr::from_bytes(path)))
        .filter(|path| !is_listed(path))
        .map(Path::to_path_buf)
        .collect())
}

fn add_those_still_there(
    saved: Vec<PathBuf>,
    folder: &Path,
    listing: &mut Listing,
) -> Result<Vec<PathBuf>, CantSave> {
    let copied = listing.copied.iter();
    let in_any_case: HashMap<String, PathBuf> = copied
        .map(|path| (lowercase(path), folder.join(path)))
        .collect();
    let is_renamed = |path: &Path, metadata: &Metadata| {
        let listed = in_any_case.get(&lowercase(path));
        listed
            .and_then(|listed| fs::symlink_metadata(listed).ok())
            .is_some_and(|listed| listed.ino() == metadata.ino())
    };
    let mut gone = Vec::new();
    for path in saved {
        match metadata_in(folder, &path) {
            Some(metadata) if !is_renamed(&path, &metadata) => listing.add(path, &metadata)?,
            _ => gone.push(path),
        }
    }
    Ok(gone)
}

fn metadata_in(folder: &Path, path: &Path) -> Option<Metadata> {
    let look = |path: &Path| fs::symlink_metadata(folder.join(path)).ok();
    let is_in_real_folders = path
        .ancestors()
        .skip(1)
        .all(|parent| look(parent).is_some_and(|metadata| metadata.is_dir()));
    let metadata = is_in_real_folders.then(|| look(path)).flatten()?;
    (metadata.is_file() || metadata.is_symlink()).then_some(metadata)
}

fn lowercase(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn joined(paths: &[PathBuf]) -> Vec<u8> {
    paths
        .iter()
        .flat_map(|path| path.as_os_str().as_bytes().iter().copied().chain([0]))
        .collect()
}
