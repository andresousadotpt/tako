use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::iter;
use std::path::{Path, PathBuf};

use super::SCRATCH;
use crate::sessions::file::SessionFile;

pub const CEILING: &str = "GIT_CEILING_DIRECTORIES";

pub fn above_scratch_folders(home: &Path) -> OsString {
    with_yours(home, env::var_os(CEILING).as_deref())
}

pub fn for_programs_in(home: &Path, file: &SessionFile) -> Option<(String, OsString)> {
    file.has_scratch_folder
        .then(|| (CEILING.to_string(), above_scratch_folders(home)))
}

fn with_yours(home: &Path, yours: Option<&OsStr>) -> OsString {
    let home = fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    let ours = home.join(SCRATCH);
    let ours_first: Vec<PathBuf> = iter::once(ours.clone())
        .chain(yours.into_iter().flat_map(env::split_paths))
        .collect();
    env::join_paths(ours_first).unwrap_or_else(|_| ours.into_os_string())
}

#[cfg(test)]
mod tests {
    use super::super::make;
    use super::*;
    use crate::git::test_repo::{TestRepo, git_command};
    use tako_protocol::types::SessionId;

    #[test]
    fn your_own_ceilings_stay() {
        let home = tempfile::tempdir().unwrap();
        let ours = fs::canonicalize(home.path()).unwrap().join(SCRATCH);
        let both = with_yours(home.path(), Some(OsStr::new("/Users/example:/Volumes")));
        let expected = format!("{}:/Users/example:/Volumes", ours.display());
        assert_eq!(both, OsString::from(expected));
        assert_eq!(with_yours(home.path(), None), ours);
    }

    #[test]
    fn git_doesnt_find_the_repo_around_a_scratch_folder() {
        let around = TestRepo::with_a_commit();
        let folder = make(around.path(), &SessionId("session".to_string())).unwrap();
        let finds_a_repo = |ceiling: Option<OsString>| {
            git_command(&folder, &["rev-parse", "--show-toplevel"])
                .envs(ceiling.map(|value| (CEILING, value)))
                .output()
                .unwrap()
                .status
                .success()
        };
        assert!(finds_a_repo(None));
        assert!(!finds_a_repo(Some(with_yours(around.path(), None))));
    }

    #[test]
    fn a_repo_that_an_arm_makes_there_still_works() {
        let around = TestRepo::with_a_commit();
        let folder = make(around.path(), &SessionId("session".to_string())).unwrap();
        let git = |args: &[&str]| {
            git_command(&folder, args)
                .env(CEILING, with_yours(around.path(), None))
                .output()
                .unwrap()
                .status
                .success()
        };
        assert!(git(&["init", "--quiet"]));
        assert!(git(&["rev-parse", "--show-toplevel"]));
    }
}
