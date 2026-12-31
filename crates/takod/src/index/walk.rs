use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;

use crate::copies::listing::often_holds_secrets;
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

pub fn goes_through_a_link(home: &Path, path: &Path) -> bool {
    path.ancestors()
        .take_while(|place| place.parent().is_some_and(|above| above != home) && *place != home)
        .any(Path::is_symlink)
}

pub fn library_files(root: &Path) -> Vec<PathBuf> {
    let mut files = files_under(root);
    files.retain(|path| !often_holds_secrets(path));
    files
}

#[derive(Default)]
pub struct ListedPlaces(HashMap<PathBuf, HashSet<PathBuf>>);

impl ListedPlaces {
    pub fn hold(&mut self, root: &Path, path: &Path) -> bool {
        let Ok(inside) = path.strip_prefix(root) else {
            return false;
        };
        let mut place = root.to_path_buf();
        inside.components().all(|name| {
            let listed = self
                .0
                .entry(place.clone())
                .or_insert_with_key(|folder| listed_in(folder));
            place.push(name);
            listed.contains(&place)
        }) && !often_holds_secrets(path)
    }
}

fn listed_in(folder: &Path) -> HashSet<PathBuf> {
    WalkBuilder::new(folder)
        .max_depth(Some(1))
        .follow_links(false)
        .build()
        .filter_map(Result::ok)
        .map(ignore::DirEntry::into_path)
        .collect()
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
    use std::os::unix::fs::symlink;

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
    fn a_link_in_your_notes_is_not_followed() {
        let home = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let home = home.path();
        fs::create_dir_all(home.join("notes/real")).unwrap();
        fs::write(home.join("notes/real/keys.md"), "# Keys\n").unwrap();
        fs::write(elsewhere.path().join("other.md"), "# Other\n").unwrap();
        symlink(elsewhere.path(), home.join("notes/folder")).unwrap();
        symlink(
            elsewhere.path().join("other.md"),
            home.join("notes/file.md"),
        )
        .unwrap();
        assert_eq!(tako_files(home), [home.join("notes/real/keys.md")]);
        let through_a_link = |path: &str| goes_through_a_link(home, &home.join(path));
        assert!(!through_a_link("notes/real/keys.md"));
        assert!(through_a_link("notes/file.md"));
        assert!(through_a_link("notes/folder/other.md"));
    }

    #[test]
    fn a_linked_notes_folder_is_followed_as_you_set_it_up() {
        let home = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        fs::write(elsewhere.path().join("keys.md"), "# Keys\n").unwrap();
        let home = home.path();
        symlink(elsewhere.path(), home.join("notes")).unwrap();
        assert_eq!(tako_files(home), [home.join("notes/keys.md")]);
        assert!(!goes_through_a_link(home, &home.join("notes/keys.md")));
    }

    #[test]
    fn a_changed_file_is_listed_only_when_a_walk_lists_it() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        for folder in [".git", "target/debug", ".hidden", "docs/api"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join(".gitignore"), "target/\n").unwrap();
        let files = [
            ("docs/api/limits.md", true),
            ("target/debug/out.rs", false),
            (".hidden/notes.md", false),
            (".env", false),
            ("docs/server.pem", false),
        ];
        let mut listed = ListedPlaces::default();
        for (file, is_listed) in files {
            let path = root.join(file);
            fs::write(&path, "text\n").unwrap();
            assert_eq!(listed.hold(root, &path), is_listed, "{file}");
        }
        assert_eq!(library_files(root), [root.join("docs/api/limits.md")]);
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
