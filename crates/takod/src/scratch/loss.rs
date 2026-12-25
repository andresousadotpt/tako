use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use tako_protocol::session::ScratchFiles;

use super::is_in_place;
use crate::copies::listing::{NEVER_COPIED_FILE, NEVER_COPIED_FOLDERS};
use crate::worktrees::MAX_FILES;
use crate::worktrees::reading::OnDisk;

const GIT_FOLDER: &str = ".git";

pub fn of(home: &Path, folder: &Path) -> io::Result<Option<ScratchFiles>> {
    if is_in_place(home, folder) {
        files_in(folder)
    } else {
        Ok(None)
    }
}

pub fn files_in(folder: &Path) -> io::Result<Option<ScratchFiles>> {
    let found = every_file(folder)?;
    if found.is_empty() {
        return Ok(None);
    }
    let more_files = found.len().saturating_sub(MAX_FILES);
    Ok(Some(ScratchFiles {
        folder: folder.to_path_buf(),
        revision: revision(folder, &found),
        more_files: u32::try_from(more_files).unwrap_or(u32::MAX),
        files: found.iter().take(MAX_FILES).map(shown).collect(),
    }))
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Found {
    path: PathBuf,
    is_whole_folder: bool,
}

fn shown(file: &Found) -> String {
    let path = file.path.to_string_lossy();
    if file.is_whole_folder {
        format!("{path}/")
    } else {
        path.into_owned()
    }
}

fn every_file(folder: &Path) -> io::Result<Vec<Found>> {
    let mut found = Vec::new();
    let mut to_read = Vec::new();
    look_in(folder, Path::new(""), &mut found, &mut to_read)?;
    while let Some(inside) = to_read.pop() {
        if look_in(folder, &inside, &mut found, &mut to_read).is_err() {
            found.push(Found {
                path: inside,
                is_whole_folder: true,
            });
        }
    }
    found.sort();
    Ok(found)
}

fn look_in(
    folder: &Path,
    inside: &Path,
    found: &mut Vec<Found>,
    to_read: &mut Vec<PathBuf>,
) -> io::Result<()> {
    let entries = fs::read_dir(folder.join(inside))?.collect::<io::Result<Vec<_>>>()?;
    for entry in entries {
        let name = entry.file_name();
        let path = inside.join(&name);
        let is_folder = entry.file_type()?.is_dir();
        if is_folder && !is_shown_whole(&name.to_string_lossy()) {
            to_read.push(path);
        } else if is_folder || name != NEVER_COPIED_FILE {
            found.push(Found {
                path,
                is_whole_folder: is_folder,
            });
        }
    }
    Ok(())
}

fn is_shown_whole(name: &str) -> bool {
    name == GIT_FOLDER || NEVER_COPIED_FOLDERS.contains(&name)
}

fn revision(folder: &Path, found: &[Found]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for file in found {
        file.path.hash(&mut hasher);
        OnDisk::of(&folder.join(&file.path)).hash(&mut hasher);
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::super::{folder_of, make};
    use super::*;
    use tako_protocol::types::SessionId;

    struct Scratch {
        home: tempfile::TempDir,
        folder: PathBuf,
    }

    impl Scratch {
        fn new() -> Scratch {
            let home = tempfile::tempdir().unwrap();
            let folder = make(home.path(), &session()).unwrap();
            Scratch { home, folder }
        }

        fn write(&self, path: &str) {
            let path = self.folder.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }

        fn lost(&self) -> Option<ScratchFiles> {
            of(self.home.path(), &self.folder).unwrap()
        }

        fn files(&self) -> Vec<String> {
            self.lost().map(|lost| lost.files).unwrap_or_default()
        }
    }

    fn session() -> SessionId {
        SessionId("session".to_string())
    }

    #[test]
    fn an_empty_scratch_folder_loses_nothing() {
        let scratch = Scratch::new();
        assert_eq!(scratch.lost(), None);
        fs::create_dir_all(scratch.folder.join("src/empty")).unwrap();
        scratch.write(".DS_Store");
        assert_eq!(scratch.lost(), None);
    }

    #[test]
    fn every_file_counts_also_a_hidden_or_an_ignored_one() {
        let scratch = Scratch::new();
        for file in [".gitignore", ".env", "build.log", "src/main.rs"] {
            scratch.write(file);
        }
        fs::write(scratch.folder.join(".gitignore"), "*.log\n").unwrap();
        assert_eq!(
            scratch.files(),
            [".env", ".gitignore", "build.log", "src/main.rs"]
        );
    }

    #[test]
    fn a_folder_that_a_tool_made_is_one_row() {
        let scratch = Scratch::new();
        for file in [
            "node_modules/a/index.js",
            "app/target/debug/app",
            "api/.git/HEAD",
        ] {
            scratch.write(file);
        }
        assert_eq!(
            scratch.files(),
            ["api/.git/", "app/target/", "node_modules/"]
        );
    }

    #[test]
    fn a_folder_that_tako_cant_read_is_one_row() {
        let scratch = Scratch::new();
        scratch.write("closed/a.txt");
        let closed = scratch.folder.join("closed");
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
        let files = scratch.files();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(files, ["closed/"]);
    }

    #[test]
    fn a_link_is_one_file_and_leads_nowhere() {
        let (scratch, outside) = (Scratch::new(), tempfile::tempdir().unwrap());
        fs::write(outside.path().join("yours.txt"), "x").unwrap();
        symlink(outside.path(), scratch.folder.join("linked")).unwrap();
        assert_eq!(scratch.files(), ["linked"]);
    }

    #[test]
    fn a_long_list_is_cut_and_says_how_many_more() {
        let scratch = Scratch::new();
        for number in 0..MAX_FILES + 2 {
            fs::write(scratch.folder.join(format!("{number}.txt")), "").unwrap();
        }
        let lost = scratch.lost().unwrap();
        assert_eq!((lost.files.len(), lost.more_files), (MAX_FILES, 2));
    }

    #[test]
    fn the_revision_follows_the_files_and_not_the_place() {
        let scratch = Scratch::new();
        scratch.write("a.txt");
        let first = scratch.lost().unwrap().revision;
        assert_eq!(scratch.lost().unwrap().revision, first);
        let moved = scratch.home.path().join("moved");
        fs::rename(&scratch.folder, &moved).unwrap();
        assert_eq!(files_in(&moved).unwrap().unwrap().revision, first);
        fs::write(moved.join("a.txt"), "longer").unwrap();
        assert_ne!(files_in(&moved).unwrap().unwrap().revision, first);
    }

    #[test]
    fn a_link_in_place_of_the_folder_loses_nothing() {
        let (home, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        fs::write(outside.path().join("yours.txt"), "x").unwrap();
        let folder = folder_of(home.path(), &session());
        fs::create_dir_all(folder.parent().unwrap()).unwrap();
        symlink(outside.path(), &folder).unwrap();
        assert_eq!(of(home.path(), &folder).unwrap(), None);
    }
}
