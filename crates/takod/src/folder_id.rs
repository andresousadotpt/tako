use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::UNIX_EPOCH;

use tako_protocol::storage::{FOLDER_HOST, RepoId};

use crate::git::arm_repo::Refusal;
use crate::git::{Git, GitError};
use crate::index::{Move, move_repo_data};
use crate::repo_id;
use crate::scratch;

const HASH_CONTEXT: &str = "tako folder ID: inode, birth time, and real path";
const GIT_FOLDER: &str = ".git";
const HEAD_COMMIT: [&str; 4] = ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"];

pub fn of(folder: &Path) -> io::Result<RepoId> {
    let hash = hash_of(folder)?;
    Ok(RepoId(format!("{FOLDER_HOST}/{hash}")))
}

pub fn hash_of(folder: &Path) -> io::Result<String> {
    let real = fs::canonicalize(folder)?;
    let metadata = fs::metadata(&real)?;
    Ok(hash(metadata.ino(), made_at(&metadata), &real))
}

pub fn hash(inode: u64, made_at: u128, real: &Path) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(HASH_CONTEXT);
    hasher.update(&inode.to_le_bytes());
    hasher.update(&made_at.to_le_bytes());
    hasher.update(real.as_os_str().as_bytes());
    hasher.finalize().to_hex().to_string()
}

pub fn made_at(metadata: &fs::Metadata) -> u128 {
    metadata
        .created()
        .ok()
        .and_then(|made| made.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos())
}

pub fn identify_repo(git: &Path, home: &Path, folder: &Path) -> Result<Option<RepoId>, GitError> {
    let repo = repo_id::identify(git, home, folder)?;
    if let Some(repo) = &repo {
        move_after_the_first_commit(home, folder, repo);
    }
    Ok(repo)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub repo: RepoId,
    pub is_plain: bool,
}

pub fn identify(git: &Path, home: &Path, folder: &Path) -> Option<Identity> {
    let repo = repo_or_folder(git, home, folder)?;
    let has_commit = if repo.has_no_name() {
        repo.has_no_remote()
    } else {
        has_a_commit(&Git::new(git, home), folder)
            .inspect_err(|error| tracing::warn!(%error, "can't ask git if a repo has a commit"))
            .ok()?
    };
    Some(Identity {
        repo,
        is_plain: !has_commit,
    })
}

pub fn why_git_doesnt_run(git: &Path, home: &Path, folder: &Path) -> Option<Refusal> {
    match Git::new(git, home).an_arm_can_write_its_hooks(folder) {
        Err(GitError::Refused(refusal)) => Some(refusal),
        _ => None,
    }
}

pub fn has_a_commit(git: &Git, folder: &Path) -> Result<bool, GitError> {
    let found = git.with_no_network().read_lines(folder, &HEAD_COMMIT)?;
    Ok(found.is_some())
}

pub fn repo_or_folder(git: &Path, home: &Path, folder: &Path) -> Option<RepoId> {
    if scratch::is_replaced(home, folder) {
        tracing::warn!(folder = %folder.display(), "a scratch folder is gone or a link");
        return None;
    }
    match identify_repo(git, home, folder) {
        Ok(Some(repo)) => Some(repo),
        Ok(None) => of(folder)
            .inspect_err(|error| tracing::warn!(%error, "a folder has no folder ID"))
            .ok(),
        Err(GitError::Refused(refusal)) if refusal.is_before_the_first_commit() => {
            tracing::warn!(%refusal, "a folder stays a plain one");
            of(folder).ok()
        }
        Err(error) => {
            tracing::warn!(?error, "can't ask git which repo a folder belongs to");
            None
        }
    }
}

pub fn before_the_first_commit(folder: &Path, repo: &RepoId) -> Option<RepoId> {
    let is_the_top_folder = folder.join(GIT_FOLDER).symlink_metadata().is_ok();
    (repo.has_no_remote() && is_the_top_folder)
        .then(|| of(folder).ok())
        .flatten()
}

fn move_after_the_first_commit(home: &Path, folder: &Path, repo: &RepoId) {
    let Some(old) = before_the_first_commit(folder, repo) else {
        return;
    };
    match move_repo_data(home, &old.0, &repo.0) {
        Ok(Move::Moved) => tracing::info!(%repo, "a folder got its first commit"),
        Ok(Move::NoData | Move::BothExist) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => tracing::warn!(%error, "can't move a folder's settings to its repo"),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use tako_protocol::types::SessionId;
    use tako_testkit::git_with_no_settings;

    use super::*;
    use crate::git::test_repo::{TestRepo, git_command};
    use crate::trust::record::repo_folder;

    const SETTINGS: &str = "settings.yaml";

    struct Kept {
        home: tempfile::TempDir,
    }

    impl Kept {
        fn new() -> Kept {
            Kept {
                home: tempfile::tempdir().unwrap(),
            }
        }

        fn keep(&self, id: &RepoId, text: &str) {
            let folder = repo_folder(self.home.path(), id);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(SETTINGS), text).unwrap();
        }

        fn read(&self, id: &RepoId) -> Option<String> {
            fs::read_to_string(repo_folder(self.home.path(), id).join(SETTINGS)).ok()
        }

        fn id_of(&self, folder: &Path) -> RepoId {
            repo_or_folder(&git_with_no_settings(), self.home.path(), folder).unwrap()
        }
    }

    #[test]
    fn a_folder_keeps_its_id_and_a_link_to_it_has_the_same() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("course");
        fs::create_dir(&folder).unwrap();
        let first = of(&folder).unwrap();
        assert!(first.is_a_folder());
        fs::write(folder.join("a.rs"), "").unwrap();
        assert_eq!(of(&folder).unwrap(), first);
        let link = root.path().join("link");
        symlink(&folder, &link).unwrap();
        assert_eq!(of(&link).unwrap(), first);
    }

    #[test]
    fn another_folder_at_the_same_path_has_another_id() {
        let root = tempfile::tempdir().unwrap();
        let (folder, old) = (root.path().join("course"), root.path().join("old"));
        fs::create_dir(&folder).unwrap();
        let first = of(&folder).unwrap();
        fs::rename(&folder, &old).unwrap();
        fs::create_dir(&folder).unwrap();
        assert_ne!(of(&folder).unwrap(), first);
        assert_ne!(of(&old).unwrap(), first);
    }

    #[test]
    fn a_folder_with_no_repo_or_no_commit_has_a_folder_id() {
        let kept = Kept::new();
        let plain = tempfile::tempdir().unwrap();
        assert_eq!(kept.id_of(plain.path()), of(plain.path()).unwrap());
        let repo = TestRepo::new();
        assert_eq!(kept.id_of(repo.path()), of(repo.path()).unwrap());
    }

    #[test]
    fn a_repo_with_a_remote_is_plain_until_its_first_commit() {
        let (kept, repo) = (Kept::new(), TestRepo::new());
        repo.git(&["remote", "add", "origin", "https://example.com/acme/api"]);
        let look = || identify(&git_with_no_settings(), kept.home.path(), repo.path()).unwrap();
        assert_eq!(look().repo.0, "example.com/acme/api");
        assert!(look().is_plain);
        repo.write("a.rs", "");
        repo.commit("First");
        assert_eq!(look().repo.0, "example.com/acme/api");
        assert!(!look().is_plain);
    }

    #[test]
    fn a_folder_with_no_repo_is_plain_and_a_repo_with_a_commit_isnt() {
        let (kept, plain) = (Kept::new(), tempfile::tempdir().unwrap());
        let is_plain = |folder: &Path| {
            let identity = identify(&git_with_no_settings(), kept.home.path(), folder);
            identity.unwrap().is_plain
        };
        assert!(is_plain(plain.path()));
        assert!(is_plain(TestRepo::new().path()));
        assert!(!is_plain(TestRepo::with_a_commit().path()));
    }

    #[test]
    fn what_tako_keeps_moves_to_the_repo_after_the_first_commit() {
        let (kept, repo) = (Kept::new(), TestRepo::new());
        let folder_id = kept.id_of(repo.path());
        kept.keep(&folder_id, "yours");
        repo.write("a.rs", "");
        repo.commit("First");
        let repo_id = kept.id_of(repo.path());
        assert!(repo_id.has_no_remote());
        assert_eq!(kept.read(&repo_id).as_deref(), Some("yours"));
        assert_eq!(kept.read(&folder_id), None);
    }

    #[test]
    fn what_a_repo_has_already_stays() {
        let (kept, repo) = (Kept::new(), TestRepo::new());
        kept.keep(&kept.id_of(repo.path()), "old");
        repo.write("a.rs", "");
        repo.commit("First");
        let repo_id = repo_id::identify(&git_with_no_settings(), kept.home.path(), repo.path());
        let repo_id = repo_id.unwrap().unwrap();
        kept.keep(&repo_id, "new");
        assert_eq!(kept.id_of(repo.path()), repo_id);
        assert_eq!(kept.read(&repo_id).as_deref(), Some("new"));
    }

    #[test]
    fn nothing_moves_to_a_repo_with_a_remote() {
        let (kept, repo) = (Kept::new(), TestRepo::new());
        let folder_id = kept.id_of(repo.path());
        kept.keep(&folder_id, "yours");
        repo.write("a.rs", "");
        repo.commit("First");
        repo.git(&["remote", "add", "origin", "https://example.com/acme/api"]);
        let repo_id = kept.id_of(repo.path());
        assert_eq!(repo_id.0, "example.com/acme/api");
        assert_eq!(kept.read(&repo_id), None);
        assert_eq!(kept.read(&folder_id).as_deref(), Some("yours"));
    }

    #[test]
    fn an_answer_for_a_folder_inside_never_counts_for_the_whole_repo() {
        let (kept, repo) = (Kept::new(), TestRepo::new());
        repo.write("week-1/a.rs", "");
        let inside = repo.path().join("week-1");
        let folder_id = kept.id_of(&inside);
        kept.keep(&folder_id, "yours");
        repo.commit("First");
        let repo_id = kept.id_of(&inside);
        assert!(repo_id.has_no_remote());
        assert_eq!(kept.read(&repo_id), None);
    }

    #[test]
    fn a_scratch_folder_is_never_a_repo_or_part_of_one() {
        let home = TestRepo::with_a_commit();
        let scratch = scratch::make(home.path(), &SessionId("session".to_string())).unwrap();
        let identity = || identify(&git_with_no_settings(), home.path(), &scratch).unwrap();
        assert_eq!(identity().repo, of(&scratch).unwrap());
        assert!(identity().is_plain);
        fs::write(scratch.join("a.rs"), "").unwrap();
        for args in [&["init", "--quiet"][..], &["add", "a.rs"]] {
            assert!(git_command(&scratch, args).status().unwrap().success());
        }
        let commit = ["commit", "--quiet", "--message", "First"];
        assert!(git_command(&scratch, &commit).status().unwrap().success());
        assert_eq!(identity().repo, of(&scratch).unwrap());
        assert!(identity().is_plain);
    }

    #[test]
    fn a_link_in_place_of_a_scratch_folder_has_no_id() {
        let (kept, outside) = (Kept::new(), tempfile::tempdir().unwrap());
        let folder = kept.home.path().join("scratch/session");
        fs::create_dir(folder.parent().unwrap()).unwrap();
        symlink(outside.path(), &folder).unwrap();
        let id = repo_or_folder(&git_with_no_settings(), kept.home.path(), &folder);
        assert_eq!(id, None);
    }

    #[test]
    fn a_folder_has_no_id_when_git_cant_run() {
        let kept = Kept::new();
        let folder = tempfile::tempdir().unwrap();
        let no_git = Path::new("/no/such/git");
        let id = repo_or_folder(no_git, kept.home.path(), folder.path());
        assert_eq!(id, None);
    }
}
