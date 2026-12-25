use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ignore::{DirEntry, WalkBuilder};

use super::SearchedFolder;

pub enum Step {
    File(FileToSearch),
    Ended(usize),
    CantRead(usize, io::Error),
}

pub struct FileToSearch {
    pub folder: usize,
    pub path: PathBuf,
    pub real_path: PathBuf,
}

pub fn steps(folders: &[SearchedFolder]) -> impl Iterator<Item = Step> + Send {
    (0..folders.len()).flat_map(|folder| {
        let (real_folder, end) = match real_folder(&folders[folder].folder) {
            Ok(real_folder) => (Some(real_folder), Step::Ended(folder)),
            Err(error) => (None, Step::CantRead(folder, error)),
        };
        let files = real_folder.map(|real_folder| {
            files_in(folders, folder).map(move |path| {
                Step::File(FileToSearch {
                    folder,
                    real_path: real_folder.join(&path),
                    path,
                })
            })
        });
        files.into_iter().flatten().chain([end])
    })
}

fn real_folder(folder: &Path) -> io::Result<PathBuf> {
    fs::read_dir(folder)?;
    fs::canonicalize(folder)
}

fn is_of_git(entry: &DirEntry) -> bool {
    entry.depth() > 0 && entry.file_name() == ".git"
}

fn files_in(
    folders: &[SearchedFolder],
    folder: usize,
) -> impl Iterator<Item = PathBuf> + Send + use<> {
    let SearchedFolder {
        folder: root,
        rules,
        ..
    } = folders[folder].clone();
    let shown_on_their_own: Vec<PathBuf> = folders
        .iter()
        .map(|other| other.folder.clone())
        .filter(|other| *other != root)
        .collect();
    WalkBuilder::new(&root)
        .parents(rules.come_from_above())
        .hidden(false)
        .follow_links(false)
        .sort_by_file_name(|one, other| one.cmp(other))
        .filter_entry(move |entry| {
            !is_of_git(entry) && !shown_on_their_own.iter().any(|other| other == entry.path())
        })
        .build()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .filter_map(move |entry| {
            let path = entry.path().strip_prefix(&root).ok()?;
            path.to_str().map(PathBuf::from)
        })
}
