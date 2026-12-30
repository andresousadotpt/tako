use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use tako_protocol::types::SessionId;

use super::Copies;
use crate::folder_id;
use crate::git::Git;
use crate::scratch;

type Known = BTreeMap<SessionId, BTreeMap<PathBuf, Arc<Copies>>>;

#[derive(Debug, Default)]
pub struct SessionCopies {
    known: Mutex<Known>,
}

impl SessionCopies {
    pub fn of(
        &self,
        git: &Git,
        home: &Path,
        session: &SessionId,
        folder: &Path,
    ) -> io::Result<Arc<Copies>> {
        let real = fs::canonicalize(folder)?;
        if scratch::is_replaced(home, folder) {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        let hash = folder_id::hash_of(&real)?;
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let copies = known
            .entry(session.clone())
            .or_default()
            .entry(real.clone())
            .or_insert_with(|| Arc::new(Copies::new(git, home, session, &real, &hash)));
        Ok(Arc::clone(copies))
    }

    pub fn end(&self, session: &SessionId) {
        let known = {
            let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
            known.remove(session)
        };
        for copies in known.unwrap_or_default().into_values() {
            copies.end();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::config::GIT;
    use crate::git::test_repo;

    #[test]
    fn a_link_in_place_of_a_scratch_folder_gets_no_copies() {
        let (home, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let session = SessionId("session".to_string());
        let folder = scratch::make(home.path(), &session).unwrap();
        let git = test_repo::git_of(Path::new(GIT));
        let of = || SessionCopies::default().of(&git, home.path(), &session, &folder);
        assert!(of().is_ok());
        fs::remove_dir(&folder).unwrap();
        assert_eq!(of().unwrap_err().kind(), io::ErrorKind::NotFound);
        symlink(outside.path(), &folder).unwrap();
        assert_eq!(of().unwrap_err().kind(), io::ErrorKind::NotADirectory);
    }

    #[test]
    fn a_folder_has_one_store_in_a_session_and_none_after_it_ends() {
        let (home, folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        fs::write(folder.path().join("a.txt"), "one").unwrap();
        let git = test_repo::git_of(Path::new(GIT));
        let session = SessionId("course".to_string());
        let all = SessionCopies::default();
        let of = |folder: &Path| all.of(&git, home.path(), &session, folder).unwrap();
        let copies = of(folder.path());
        assert!(Arc::ptr_eq(&copies, &of(&folder.path().join("."))));
        assert!(copies.save().unwrap().is_first);
        all.end(&session);
        fs::remove_dir_all(home.path().join("sessions")).unwrap();
        assert!(copies.save().is_err());
        assert!(!home.path().join("sessions").exists());
        assert!(of(folder.path()).save().unwrap().is_first);
    }
}
