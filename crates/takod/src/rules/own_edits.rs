use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use super::action::Action;
use super::paths;

const GIT_FOLDER: &str = ".git";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnEdits {
    folder: Option<PathBuf>,
    protected: Vec<PathBuf>,
}

impl OwnEdits {
    pub fn inside(folder: &Path, protected: impl IntoIterator<Item = String>) -> OwnEdits {
        OwnEdits {
            folder: Some(paths::resolve(folder)),
            protected: protected.into_iter().map(PathBuf::from).collect(),
        }
    }

    pub fn cover(&self, actions: &[Action]) -> bool {
        !actions.is_empty()
            && actions
                .iter()
                .all(|action| matches!(action, Action::Edit(path) if self.covers(path)))
    }

    fn covers(&self, path: &Path) -> bool {
        let inside = self
            .folder
            .as_deref()
            .and_then(|folder| path.strip_prefix(folder).ok());
        inside.is_some_and(|inside| {
            is_a_file_below(inside)
                && !holds_git(inside)
                && !self
                    .protected
                    .iter()
                    .any(|protected| is_at_or_around(inside, protected))
        })
    }
}

fn is_a_file_below(inside: &Path) -> bool {
    inside.components().next().is_some()
        && inside
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn holds_git(inside: &Path) -> bool {
    inside
        .components()
        .any(|part| is_same_name(part.as_os_str(), OsStr::new(GIT_FOLDER)))
}

fn is_at_or_around(inside: &Path, protected: &Path) -> bool {
    inside
        .components()
        .zip(protected.components())
        .all(|(one, other)| is_same_name(one.as_os_str(), other.as_os_str()))
}

fn is_same_name(one: &OsStr, other: &OsStr) -> bool {
    one.to_string_lossy().to_lowercase() == other.to_string_lossy().to_lowercase()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    fn covers(folder: &Path, path: &str) -> bool {
        let protected = [".claude/settings.json", ".agents", ".mcp.json"].map(String::from);
        let edit = Action::Edit(paths::resolve(&folder.join(path)));
        OwnEdits::inside(folder, protected).cover(&[edit])
    }

    #[test]
    fn covers_files_in_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        for path in ["note.txt", "src/new/lib.rs", ".github/x.yml", ".gitignore"] {
            assert!(covers(folder.path(), path), "{path}");
        }
    }

    #[test]
    fn never_covers_git_or_the_config_of_an_agent() {
        let folder = tempfile::tempdir().unwrap();
        for path in [
            ".git",
            ".git/config",
            ".GIT/hooks/pre-commit",
            "vendored/.git/config",
            ".claude",
            ".claude/settings.json",
            ".Claude/Settings.json",
            ".agents/hooks.json",
            ".mcp.json",
        ] {
            assert!(!covers(folder.path(), path), "{path}");
        }
    }

    #[test]
    fn never_covers_a_file_outside_the_folder() {
        let outer = tempfile::tempdir().unwrap();
        let folder = outer.path().join("work");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(outer.path().join("other")).unwrap();
        symlink("../other", folder.join("link")).unwrap();
        for path in ["../note.txt", "../work-2/note.txt", "link/note.txt", ""] {
            assert!(!covers(&folder, path), "{path}");
        }
        assert!(!covers(&folder, "missing/../../note.txt"));
    }

    #[test]
    fn covers_only_requests_that_do_nothing_else() {
        let folder = tempfile::tempdir().unwrap();
        let own = OwnEdits::inside(folder.path(), []);
        let edit = Action::Edit(paths::resolve(&folder.path().join("a.txt")));
        assert!(own.cover(std::slice::from_ref(&edit)));
        assert!(!own.cover(&[]));
        assert!(!own.cover(&[edit.clone(), Action::Unknown]));
        assert!(!own.cover(&[edit.clone(), Action::Run("ls".to_string())]));
        assert!(!OwnEdits::default().cover(&[edit]));
    }
}
