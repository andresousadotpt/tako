use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::listing::{Limits, Listing};
use super::scope::Scope;
use super::store::Store;
use super::{CantSave, LeftOut, index};
use crate::git::changes::{self, Change};
use crate::git::{Git, GitError};
use crate::worktrees::MAX_FILES;

const INDEX: &str = "index";

#[derive(Debug)]
pub struct Look {
    pub git: Git,
    pub changes: Vec<Change>,
    pub left_out: Vec<LeftOut>,
    _index: tempfile::TempDir,
}

pub fn since(
    store: &Store,
    folder: &Path,
    limits: Limits,
    base: &str,
    scope: &Scope,
) -> Result<Look, CantSave> {
    let mut listing = Listing::of(folder, limits, scope)?;
    let place = tempfile::tempdir()?;
    let own_index = place.path().join(INDEX);
    store.copy_index_to(&own_index)?;
    let git = store.git().clone().with_index(&own_index);

    let saved = index::saved(&git, folder)?;
    index::remove_what_is_gone(&git, folder, &saved, &mut listing)?;
    let (new, more_new) = new_files(&saved, &listing);
    index::expect(&git, folder, &new)?;

    let only: Vec<&str> = scope.paths().filter_map(Path::to_str).collect();
    let mut changes = changes::since_only(&git, folder, base, &only)?;
    changes.extend(more_new.into_iter().map(Change::added_with_no_counts));
    Ok(Look {
        git,
        changes,
        left_out: listing.left_out,
        _index: place,
    })
}

fn new_files(saved: &[PathBuf], listing: &Listing) -> (Vec<PathBuf>, Vec<String>) {
    let saved: HashSet<&Path> = saved.iter().map(PathBuf::as_path).collect();
    let mut new: Vec<PathBuf> = listing
        .copied
        .iter()
        .filter(|path| !saved.contains(path.as_path()))
        .cloned()
        .collect();
    new.sort();
    let more = new.split_off(new.len().min(MAX_FILES));
    let more = more.iter().map(|path| path.to_string_lossy().into_owned());
    (new, more.collect())
}

impl From<CantSave> for GitError {
    fn from(error: CantSave) -> GitError {
        match error {
            CantSave::HoldsTooMuch => GitError::Files(std::io::Error::other(
                "The folder holds too much to compare.",
            )),
            CantSave::Failed(error) => error,
        }
    }
}
