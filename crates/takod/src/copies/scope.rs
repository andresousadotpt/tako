use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const MAX_PATHS: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Everything,
    Only(Paths),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paths {
    paths: BTreeSet<PathBuf>,
    on_the_way: BTreeSet<PathBuf>,
}

impl Scope {
    pub fn only(paths: impl IntoIterator<Item = PathBuf>) -> Scope {
        let mut only = Paths::default();
        for path in paths {
            if path.as_os_str().is_empty() || only.paths.len() == MAX_PATHS {
                return Scope::Everything;
            }
            only.on_the_way.extend(folders_above(&path));
            only.paths.insert(path);
        }
        Scope::Only(only)
    }

    pub fn and(self, other: Scope) -> Scope {
        match (self, other) {
            (Scope::Only(one), Scope::Only(other)) => {
                Scope::only(one.paths.into_iter().chain(other.paths))
            }
            (Scope::Everything, _) | (_, Scope::Everything) => Scope::Everything,
        }
    }

    pub fn reaches(&self, path: &Path) -> bool {
        match self {
            Scope::Everything => true,
            Scope::Only(only) => {
                only.on_the_way.contains(path)
                    || path.ancestors().any(|part| only.paths.contains(part))
            }
        }
    }

    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        let only = match self {
            Scope::Everything => None,
            Scope::Only(only) => Some(&only.paths),
        };
        only.into_iter().flatten().map(PathBuf::as_path)
    }
}

fn folders_above(path: &Path) -> impl Iterator<Item = PathBuf> {
    path.ancestors().skip(1).map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(paths: &[&str]) -> Scope {
        Scope::only(paths.iter().map(PathBuf::from))
    }

    #[test]
    fn reaches_a_path_whats_in_it_and_the_folders_above_it() {
        let scope = only(&["week-1/notes", "data.csv"]);
        for path in [
            "",
            "week-1",
            "week-1/notes",
            "week-1/notes/a.md",
            "data.csv",
        ] {
            assert!(scope.reaches(Path::new(path)), "{path}");
        }
        for path in ["week-2", "week-1/other.md", "week-1/notes.md"] {
            assert!(!scope.reaches(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn the_folder_itself_and_too_many_paths_are_everything() {
        assert_eq!(only(&["a.md", ""]), Scope::Everything);
        let paths = |count: usize| (0..count).map(|n| PathBuf::from(format!("{n}.md")));
        assert_ne!(Scope::only(paths(MAX_PATHS)), Scope::Everything);
        assert_eq!(Scope::only(paths(MAX_PATHS + 1)), Scope::Everything);
    }

    #[test]
    fn two_scopes_reach_what_each_one_does() {
        assert_eq!(only(&["a"]).and(only(&["b"])), only(&["a", "b"]));
        assert_eq!(only(&["a"]).and(Scope::Everything), Scope::Everything);
    }
}
