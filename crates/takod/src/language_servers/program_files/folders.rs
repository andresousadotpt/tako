use std::ffi::OsStr;
use std::fs::{self, DirEntry};
use std::path::{Component, Path, PathBuf};

use super::{CARGO_FOLDER, PROGRAM_FILES};

const GIT: &str = ".git";

pub struct FoldersToCheck {
    open: Vec<PathBuf>,
    linked: Vec<PathBuf>,
}

impl FoldersToCheck {
    pub fn under(root: &Path) -> FoldersToCheck {
        FoldersToCheck {
            open: vec![root.to_path_buf()],
            linked: Vec::new(),
        }
    }

    fn look_into(&mut self, folder: &Path) -> bool {
        let Ok(entries) = fs::read_dir(folder) else {
            return false;
        };
        let mut may_hold_one = false;
        for entry in entries.flatten() {
            may_hold_one |= may_name_a_program_file(&entry.file_name());
            self.follow(&entry);
        }
        may_hold_one
    }

    fn follow(&mut self, entry: &DirEntry) {
        let Ok(kind) = entry.file_type() else {
            return;
        };
        if kind.is_dir() && entry.file_name() != GIT {
            self.open.push(entry.path());
        } else if kind.is_symlink() && entry.path().is_dir() {
            self.linked.push(entry.path());
        }
    }
}

impl Iterator for FoldersToCheck {
    type Item = PathBuf;

    fn next(&mut self) -> Option<PathBuf> {
        if let Some(linked) = self.linked.pop() {
            return Some(linked);
        }
        while let Some(folder) = self.open.pop() {
            if self.look_into(&folder) {
                return Some(folder);
            }
            if let Some(linked) = self.linked.pop() {
                return Some(linked);
            }
        }
        None
    }
}

pub fn names_a_program_file(path: &Path) -> bool {
    path.components().any(|part| match part {
        Component::Normal(name) => may_name_a_program_file(name),
        _ => false,
    })
}

fn may_name_a_program_file(name: &OsStr) -> bool {
    !name.is_ascii()
        || PROGRAM_FILES
            .iter()
            .map(|(file, _)| *file)
            .filter(|file| !file.contains('/'))
            .chain([CARGO_FOLDER])
            .any(|file| name.eq_ignore_ascii_case(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_counts_in_any_case_and_in_any_folder() {
        for path in [
            "rust-toolchain",
            "native/rust-toolchain.toml",
            "Rust-Analyzer.toml",
            ".rust-project.json",
            ".cargo/config.toml",
            ".CARGO/registry",
            "ru\u{17f}t-toolchain",
        ] {
            assert!(names_a_program_file(Path::new(path)), "{path}");
        }
        for path in ["src/main.rs", "Cargo.toml", "rust-toolchain.md"] {
            assert!(!names_a_program_file(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn only_folders_that_may_hold_one_need_a_check() {
        let root = tempfile::tempdir().unwrap();
        for folder in ["src", "native/.cargo", ".git/hooks"] {
            fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        fs::write(root.path().join(".git/rust-toolchain"), "stable").unwrap();
        let folders: Vec<PathBuf> = FoldersToCheck::under(root.path()).collect();
        assert_eq!(folders, [root.path().join("native")]);
    }
}
