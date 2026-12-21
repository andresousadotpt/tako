use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use super::remove::Removal;
use crate::git::GitError;

pub const GIT_POINTER: &str = ".git";
const POINTS_TO: &str = "gitdir:";
const NAMES_FROM_SESSION_TO_ARM: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Elsewhere,
    Missing,
    Empty,
    Worktree { repo: Option<PathBuf> },
}

pub fn of(removal: &Removal) -> Result<Place, GitError> {
    let worktree = &removal.worktree;
    let Some(names) = names_in_the_session(removal) else {
        return if is_missing(worktree) {
            Ok(Place::Elsewhere)
        } else {
            Err(refused(worktree, "isn't in the session's own folder"))
        };
    };
    let mut path = removal.worktrees.clone();
    for name in names {
        path.push(name);
        match fs::symlink_metadata(&path) {
            Ok(found) if found.is_dir() => {}
            Ok(_) => return Err(refused(&path, "isn't a folder tako made")),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Place::Missing),
            Err(error) => return Err(GitError::Io(error)),
        }
    }
    place_of_folder(worktree)
}

fn names_in_the_session(removal: &Removal) -> Option<Vec<PathBuf>> {
    let inside = removal.worktree.strip_prefix(&removal.worktrees).ok()?;
    let names: Vec<PathBuf> = inside
        .components()
        .map(|part| match part {
            Component::Normal(name) => Some(PathBuf::from(name)),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let session = names.len().checked_sub(NAMES_FROM_SESSION_TO_ARM)?;
    let is_in_a_repo = session > 0;
    (is_in_a_repo && names[session] == Path::new(&removal.session.0)).then_some(names)
}

fn place_of_folder(worktree: &Path) -> Result<Place, GitError> {
    let pointer = worktree.join(GIT_POINTER);
    match fs::symlink_metadata(&pointer) {
        Ok(found) if found.is_file() => {
            let text = fs::read_to_string(&pointer).map_err(GitError::Io)?;
            Ok(Place::Worktree {
                repo: repo_in_pointer(worktree, &text),
            })
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            if is_empty(worktree).map_err(GitError::Io)? {
                Ok(Place::Empty)
            } else {
                Err(refused(
                    worktree,
                    "has no .git file, so tako can't check it",
                ))
            }
        }
        Ok(_) => Err(refused(&pointer, "isn't the file git made")),
        Err(error) => Err(GitError::Io(error)),
    }
}

fn repo_in_pointer(worktree: &Path, text: &str) -> Option<PathBuf> {
    let record = worktree.join(text.trim().strip_prefix(POINTS_TO)?.trim());
    let records = record.parent()?;
    records
        .ends_with(super::WORKTREES)
        .then(|| records.parent().map(Path::to_path_buf))?
}

fn is_empty(folder: &Path) -> io::Result<bool> {
    Ok(fs::read_dir(folder)?.next().is_none())
}

pub fn is_missing(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|error| error.kind() == ErrorKind::NotFound)
}

impl Place {
    pub fn lost_its_repo(&self, folder: &Path) -> bool {
        matches!(self, Place::Worktree { repo: Some(repo) } if is_missing(repo))
            && is_missing(folder)
    }
}

pub fn refused(path: &Path, reason: &str) -> GitError {
    GitError::Failed {
        command: "git worktree remove".to_string(),
        exit: None,
        output: format!("{} {reason}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use tako_protocol::storage::RepoId;
    use tako_protocol::types::SessionId;

    use super::*;

    const INSIDE: &str = "github.com/acme/api/retry/writer-1";

    fn removal(root: &Path, worktree: PathBuf) -> Removal {
        Removal {
            worktrees: root.to_path_buf(),
            session: SessionId("retry".to_string()),
            worktree,
            folder: PathBuf::from("/no/such/repo"),
            repo: RepoId("github.com/acme/api".to_string()),
            branch: "tako/retry/writer-1".to_string(),
            base: "9f2c1e0".to_string(),
        }
    }

    fn place(root: &Path, worktree: PathBuf) -> Result<Place, GitError> {
        of(&removal(root, worktree))
    }

    fn worktree_with_pointer(root: &Path, pointer: &str) -> PathBuf {
        let worktree = root.join(INSIDE);
        fs::create_dir_all(&worktree).unwrap();
        fs::write(worktree.join(GIT_POINTER), pointer).unwrap();
        worktree
    }

    #[test]
    fn a_worktree_names_its_repo() {
        let root = tempfile::tempdir().unwrap();
        let pointer = "gitdir: /code/api/.git/worktrees/writer-1\n";
        let worktree = worktree_with_pointer(root.path(), pointer);
        let repo = Some(PathBuf::from("/code/api/.git"));
        assert_eq!(
            place(root.path(), worktree).unwrap(),
            Place::Worktree { repo }
        );
    }

    #[test]
    fn a_pointer_to_something_else_names_no_repo() {
        let root = tempfile::tempdir().unwrap();
        for pointer in ["", "gitdir: /code/api/.git", "/code/api"] {
            let worktree = worktree_with_pointer(root.path(), pointer);
            assert_eq!(
                place(root.path(), worktree).unwrap(),
                Place::Worktree { repo: None }
            );
        }
    }

    #[test]
    fn a_folder_outside_the_session_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        for worktree in [
            outside.path().to_path_buf(),
            root.path().to_path_buf(),
            root.path().join("github.com/acme/api/other/writer-1"),
            root.path().join("retry/writer-1"),
            root.path().join("github.com/acme/api/retry"),
            root.path().join("github.com/../retry/writer-1"),
        ] {
            fs::create_dir_all(&worktree).unwrap();
            assert!(place(root.path(), worktree).is_err());
        }
    }

    #[test]
    fn a_missing_folder_outside_the_session_is_left_alone() {
        let root = tempfile::tempdir().unwrap();
        let worktree = PathBuf::from("/no/such/worktree");
        assert_eq!(place(root.path(), worktree).unwrap(), Place::Elsewhere);
    }

    #[test]
    fn a_symlink_on_the_way_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let yours = tempfile::tempdir().unwrap();
        fs::write(yours.path().join(GIT_POINTER), "gitdir: /x/worktrees/y").unwrap();
        fs::create_dir(yours.path().join("writer-1")).unwrap();
        let session = root.path().join("github.com/acme/api/retry");
        fs::create_dir_all(&session).unwrap();
        symlink(yours.path(), session.join("writer-1")).unwrap();
        assert!(place(root.path(), root.path().join(INSIDE)).is_err());

        fs::remove_file(session.join("writer-1")).unwrap();
        fs::remove_dir(&session).unwrap();
        symlink(yours.path(), &session).unwrap();
        assert!(place(root.path(), root.path().join(INSIDE)).is_err());
    }

    #[test]
    fn only_an_empty_folder_may_have_no_pointer() {
        let root = tempfile::tempdir().unwrap();
        let worktree = root.path().join(INSIDE);
        fs::create_dir_all(&worktree).unwrap();
        assert_eq!(place(root.path(), worktree.clone()).unwrap(), Place::Empty);
        fs::write(worktree.join("notes.txt"), "mine\n").unwrap();
        assert!(place(root.path(), worktree).is_err());
    }

    #[test]
    fn a_folder_that_cant_be_read_isnt_missing() {
        let parent = tempfile::tempdir().unwrap();
        let locked = parent.path().join("locked");
        fs::create_dir_all(locked.join("web")).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let missing = is_missing(&locked.join("web"));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!missing);
        assert!(is_missing(&locked.join("api")));
    }
}
