use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder};
use std::io::{self, ErrorKind};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Component, Path, PathBuf};

use super::GitError;
use crate::atomic;
use crate::layout::FOLDER_MODE;
use crate::sessions::SESSIONS;
use crate::worktrees::WORKTREES;
use crate::worktrees::place::POINTS_TO;

const RECORDS: &str = "git-folders";

#[derive(Debug, Clone)]
pub struct GitFolders {
    worktrees: PathBuf,
    sessions: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitFolder {
    own: PathBuf,
    shared: PathBuf,
}

impl GitFolder {
    pub fn of_a_worktree(own: PathBuf) -> Option<GitFolder> {
        let records = own.parent()?;
        let shared = records.ends_with(WORKTREES).then(|| records.parent())??;
        Some(GitFolder {
            shared: shared.to_path_buf(),
            own,
        })
    }

    pub fn shared(&self) -> &Path {
        &self.shared
    }

    pub fn pointer(&self) -> Vec<u8> {
        [
            POINTS_TO.as_bytes(),
            b" ",
            self.own.as_os_str().as_bytes(),
            b"\n",
        ]
        .concat()
    }

    pub fn env(self, worktree: &Path) -> [(&'static str, OsString); 3] {
        [
            ("GIT_DIR", self.own.into()),
            ("GIT_COMMON_DIR", self.shared.into()),
            ("GIT_WORK_TREE", worktree.into()),
        ]
    }
}

impl GitFolders {
    pub fn in_home(home: &Path) -> GitFolders {
        GitFolders {
            worktrees: home.join(WORKTREES),
            sessions: home.join(SESSIONS),
        }
    }

    pub fn of(&self, folder: &Path) -> Result<Option<GitFolder>, GitError> {
        let Some(inside) = self.inside_the_worktrees(folder) else {
            return Ok(None);
        };
        self.read(&inside)
            .map_err(|error| cant_tell(folder, &error))
            .map(Some)
    }

    fn read(&self, inside: &Path) -> io::Result<GitFolder> {
        let bytes = fs::read(self.record(inside)?)?;
        GitFolder::of_a_worktree(PathBuf::from(OsStr::from_bytes(&bytes)))
            .ok_or_else(|| io::Error::other("its record isn't the git folder of a worktree"))
    }

    pub fn keep(&self, worktree: &Path, own: &Path) -> io::Result<()> {
        let inside = self
            .inside_the_worktrees(worktree)
            .ok_or_else(not_a_worktree)?;
        let record = self.record(&inside)?;
        if let Some(folder) = record.parent() {
            DirBuilder::new()
                .recursive(true)
                .mode(FOLDER_MODE)
                .create(folder)?;
        }
        atomic::replace_file(&record, own.as_os_str().as_bytes())
    }

    pub fn has(&self, worktree: &Path) -> bool {
        self.of(worktree).is_ok_and(|found| found.is_some())
    }

    fn inside_the_worktrees(&self, folder: &Path) -> Option<PathBuf> {
        let inside = |worktrees: &Path| folder.strip_prefix(worktrees).ok().map(Path::to_path_buf);
        inside(&self.worktrees).or_else(|| inside(&self.worktrees.canonicalize().ok()?))
    }

    fn record(&self, inside: &Path) -> io::Result<PathBuf> {
        let names: Option<Vec<&OsStr>> = inside.components().map(name).collect();
        match names.as_deref() {
            Some([repo @ .., session, arm]) if !repo.is_empty() => {
                let of_the_session = self.sessions.join(session).join(RECORDS);
                let of_the_repo = of_the_session.join(repo.iter().collect::<PathBuf>());
                Ok(of_the_repo.join(arm))
            }
            _ => Err(not_a_worktree()),
        }
    }
}

fn name(part: Component<'_>) -> Option<&OsStr> {
    match part {
        Component::Normal(name) => Some(name),
        _ => None,
    }
}

fn not_a_worktree() -> io::Error {
    io::Error::other("it isn't the folder of a worktree")
}

fn cant_tell(folder: &Path, error: &io::Error) -> GitError {
    let reason = match error.kind() {
        ErrorKind::NotFound => "it has no record".to_string(),
        _ => error.to_string(),
    };
    let message = format!(
        "tako can't tell which repo {} belongs to: {reason}",
        folder.display()
    );
    GitError::Files(io::Error::new(error.kind(), message))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INSIDE: &str = "github.com/acme/api/retry/writer-1";
    const OWN: &str = "/code/api/.git/worktrees/writer-1";

    #[test]
    fn a_worktree_has_the_git_folder_tako_kept() {
        let home = tempfile::tempdir().unwrap();
        let folders = GitFolders::in_home(home.path());
        let worktree = home.path().join(WORKTREES).join(INSIDE);
        assert!(!folders.has(&worktree));
        folders.keep(&worktree, Path::new(OWN)).unwrap();
        let found = folders.of(&worktree).unwrap().unwrap();
        assert_eq!(
            found.env(&worktree),
            [
                ("GIT_DIR", OWN.into()),
                ("GIT_COMMON_DIR", "/code/api/.git".into()),
                ("GIT_WORK_TREE", worktree.into()),
            ]
        );
    }

    #[test]
    fn the_real_path_of_a_worktree_has_the_same_git_folder() {
        let real = tempfile::tempdir().unwrap();
        let links = tempfile::tempdir().unwrap();
        let home = links.path().join("home");
        std::os::unix::fs::symlink(real.path(), &home).unwrap();
        let worktree = home.join(WORKTREES).join(INSIDE);
        fs::create_dir_all(&worktree).unwrap();
        let folders = GitFolders::in_home(&home);
        folders.keep(&worktree, Path::new(OWN)).unwrap();
        assert!(folders.has(&worktree.canonicalize().unwrap()));
    }

    #[test]
    fn worktrees_with_one_name_in_two_repos_each_have_their_own_git_folder() {
        let home = tempfile::tempdir().unwrap();
        let folders = GitFolders::in_home(home.path());
        let worktrees = home.path().join(WORKTREES);
        let api = worktrees.join(INSIDE);
        let web = worktrees.join("github.com/acme/web/retry/writer-1");
        folders.keep(&api, Path::new(OWN)).unwrap();
        assert!(!folders.has(&web));
        let own_of_web = PathBuf::from("/code/web/.git/worktrees/writer-1");
        folders.keep(&web, &own_of_web).unwrap();
        let own = |worktree: &Path| folders.of(worktree).unwrap().unwrap().own;
        assert_eq!(own(&api), Path::new(OWN));
        assert_eq!(own(&web), own_of_web);
    }

    #[test]
    fn a_folder_in_the_worktrees_with_no_record_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let folders = GitFolders::in_home(home.path());
        let worktrees = home.path().join(WORKTREES);
        for inside in ["", "retry/writer-1", INSIDE, "a/../b/retry/writer-1"] {
            let error = folders.of(&worktrees.join(inside)).unwrap_err();
            assert!(error.to_string().starts_with("tako can't tell"), "{error}");
        }
    }

    #[test]
    fn a_record_that_names_another_folder_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let folders = GitFolders::in_home(home.path());
        let worktree = home.path().join(WORKTREES).join(INSIDE);
        folders
            .keep(&worktree, Path::new("/code/api/.git"))
            .unwrap();
        assert!(folders.of(&worktree).is_err());
    }

    #[test]
    fn your_own_folder_has_none() {
        let home = tempfile::tempdir().unwrap();
        let folders = GitFolders::in_home(home.path());
        assert_eq!(folders.of(Path::new("/code/api")).unwrap(), None);
    }
}
