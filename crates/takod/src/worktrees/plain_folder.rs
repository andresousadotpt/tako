use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::reading::Reading;
use crate::copies::scope::Scope;
use crate::copies::{Copies, LeftOut, Look};
use crate::git::GitError;
use crate::git::changes::{self, Change};

pub struct ReadFolder {
    pub reading: Reading,
    pub look: Look,
    left_out: Vec<LeftOut>,
    scope: Scope,
}

impl ReadFolder {
    pub fn is_as_in(&self, folder: &Path, save: &str) -> bool {
        let only: Vec<&str> = self.scope.paths().filter_map(Path::to_str).collect();
        let changes = changes::since_only(&self.look.git, folder, save, &only);
        changes.is_ok_and(|changes| without(&self.left_out, changes).is_empty())
    }
}

pub fn read(
    copies: &Copies,
    folder: &Path,
    base: &str,
    scope: Scope,
    before: Option<&Reading>,
) -> Result<ReadFolder, GitError> {
    let scope = match before {
        Some(before) => scope.and(Scope::only(paths_of(before))),
        None => Scope::Everything,
    };
    let mut look = copies.look(base, &scope)?;
    let mut left_out = std::mem::take(&mut look.left_out);
    if let Some(before) = before {
        let still_true = before
            .left_out
            .iter()
            .filter(|one| !scope.reaches(&one.path));
        left_out.extend(still_true.cloned());
        left_out.sort_by(|one, other| one.path.cmp(&other.path));
    }
    let changes = std::mem::take(&mut look.changes);
    let changes = without(&left_out, changes);
    Ok(ReadFolder {
        reading: Reading::of_your_folder(folder, changes, left_out.clone()),
        look,
        left_out,
        scope,
    })
}

fn paths_of(reading: &Reading) -> impl Iterator<Item = PathBuf> {
    let changes = reading.files.values().map(|file| &file.change);
    changes.flat_map(|change| {
        let old_path = change.old_path.iter();
        old_path.chain([&change.path]).map(PathBuf::from)
    })
}

fn without(left_out: &[LeftOut], mut changes: Vec<Change>) -> Vec<Change> {
    let left_out: HashSet<&Path> = left_out.iter().map(|one| one.path.as_path()).collect();
    changes.retain(|change| {
        let mut parts = Path::new(&change.path).ancestors();
        !parts.any(|part| left_out.contains(part))
    });
    changes
}

#[cfg(test)]
mod tests;
