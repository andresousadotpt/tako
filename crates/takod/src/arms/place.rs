use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::worktrees::Worktree;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Place {
    Worktree(Worktree),
    YourFolder { your_folder: PathBuf },
}

impl Place {
    pub fn folder(&self) -> &Path {
        match self {
            Place::Worktree(worktree) => &worktree.worktree,
            Place::YourFolder { your_folder } => your_folder,
        }
    }

    pub fn worktree(&self) -> Option<&Worktree> {
        match self {
            Place::Worktree(worktree) => Some(worktree),
            Place::YourFolder { .. } => None,
        }
    }

    pub fn your_folder(&self) -> Option<&Path> {
        match self {
            Place::Worktree(_) => None,
            Place::YourFolder { your_folder } => Some(your_folder),
        }
    }
}

impl From<Worktree> for Place {
    fn from(worktree: Worktree) -> Place {
        Place::Worktree(worktree)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_worktree_has_a_branch() {
        let worktree = Worktree {
            worktree: PathBuf::from("/w"),
            branch: "tako/api/writer-1".to_string(),
            base: "abc".to_string(),
            base_branch: None,
        };
        let place = Place::from(worktree.clone());
        assert_eq!(place.folder(), Path::new("/w"));
        assert_eq!(place.worktree(), Some(&worktree));
        assert_eq!(place.your_folder(), None);
        let place = Place::YourFolder {
            your_folder: PathBuf::from("/course"),
        };
        assert_eq!(place.folder(), Path::new("/course"));
        assert_eq!(place.worktree(), None);
        assert_eq!(place.your_folder(), Some(Path::new("/course")));
    }
}
