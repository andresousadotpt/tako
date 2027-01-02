pub mod arm;
pub mod bot;
pub mod check;
pub mod fields;
mod folder;
pub mod frontmatter;
pub mod loop_file;
pub mod name;
mod nearest;
pub mod new_file;
mod permissions;
mod places;
pub mod schedule;
mod shipped;

use std::path::{Path, PathBuf};

use tako_protocol::repo_or_folder::RepoOrFolder;

pub use folder::{DefinitionFile, Kind};
pub use nearest::Arms;
pub use places::{Folder, Places};
pub use shipped::{shipped_arms, shipped_file, shipped_loops};

use crate::trust::files::TAKO_FOLDER;
use crate::trust::links::why_tako_ignores;

pub fn your_files<T>(home: &Path, kind: &Kind<T>) -> Vec<DefinitionFile<T>> {
    folder::read(&home.join(kind.folder), kind, |_| None)
}

pub fn repo_files<T>(repo: &Path, own: RepoOrFolder, kind: &Kind<T>) -> Vec<DefinitionFile<T>> {
    let folder = repo_folder(repo, kind);
    if why_tako_ignores(repo, &folder, own).is_some() {
        return Vec::new();
    }
    folder::read(&folder, kind, |file| why_tako_ignores(repo, file, own))
}

pub fn repo_folder<T>(repo: &Path, kind: &Kind<T>) -> PathBuf {
    repo.join(TAKO_FOLDER).join(kind.folder)
}
