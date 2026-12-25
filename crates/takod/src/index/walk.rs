use std::path::{Path, PathBuf};

use ignore::WalkBuilder;

use crate::index::docs;
use crate::scratch;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreRules {
    AlsoFromAbove,
    OnlyInside,
}

impl IgnoreRules {
    pub fn of(home: &Path, folder: &Path) -> IgnoreRules {
        if scratch::holds(home, folder) {
            IgnoreRules::OnlyInside
        } else {
            IgnoreRules::AlsoFromAbove
        }
    }

    pub fn come_from_above(self) -> bool {
        self == IgnoreRules::AlsoFromAbove
    }
}

pub fn tako_files(home: &Path) -> Vec<PathBuf> {
    docs::DOC_FOLDERS
        .iter()
        .flat_map(|folder| files_under(&home.join(folder)))
        .filter(|path| {
            path.strip_prefix(home)
                .is_ok_and(|relative| docs::place(relative).is_some())
        })
        .collect()
}

pub fn library_files(root: &Path) -> Vec<PathBuf> {
    files_under(root)
}

fn files_under(folder: &Path) -> Vec<PathBuf> {
    if !folder.is_dir() {
        return Vec::new();
    }
    let mut files: Vec<PathBuf> = each_file(folder, IgnoreRules::AlsoFromAbove).collect();
    files.sort();
    files
}

pub fn each_file(folder: &Path, rules: IgnoreRules) -> impl Iterator<Item = PathBuf> {
    WalkBuilder::new(folder)
        .parents(rules.come_from_above())
        .follow_links(false)
        .build()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .map(ignore::DirEntry::into_path)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn finds_notes_and_memory_but_not_settings() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        fs::create_dir_all(home.join("notes")).unwrap();
        fs::create_dir_all(home.join("memory/inbox/facts")).unwrap();
        fs::write(home.join("notes/oauth.md"), "# OAuth\n").unwrap();
        fs::write(home.join("memory/inbox/facts/emails.md"), "x\n").unwrap();
        fs::write(home.join("settings.yaml"), "appearance: dark\n").unwrap();
        let found = tako_files(home);
        assert_eq!(
            found,
            [
                home.join("notes/oauth.md"),
                home.join("memory/inbox/facts/emails.md")
            ]
        );
    }

    #[test]
    fn skips_what_git_ignores() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("target")).unwrap();
        fs::write(root.join(".gitignore"), "target/\n").unwrap();
        fs::write(root.join("main.rs"), "fn main() {}\n").unwrap();
        fs::write(root.join("target/out.rs"), "fn built() {}\n").unwrap();
        assert_eq!(library_files(root), [root.join("main.rs")]);
    }
}
