use std::path::PathBuf;

use tako_protocol::RpcError;
use tako_protocol::types::{SessionId, SessionSummary};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub session: SessionId,
    pub is_new: bool,
}

#[derive(Debug, Default)]
pub struct Sessions {
    newest_first: Vec<SessionSummary>,
    opened_count: u64,
}

impl Sessions {
    pub fn open(&mut self, folders: Vec<PathBuf>) -> Opened {
        match self.position_of(&folders) {
            Some(position) => self.bring_to_front(position),
            None => self.add(folders),
        }
    }

    pub fn count(&self) -> u32 {
        u32::try_from(self.newest_first.len()).unwrap_or(u32::MAX)
    }

    pub fn folders(&self, session: &SessionId) -> Option<Vec<PathBuf>> {
        self.newest_first
            .iter()
            .find(|summary| summary.session == *session)
            .map(|summary| summary.folders.clone())
    }

    pub fn list(&self) -> Vec<SessionSummary> {
        self.newest_first.clone()
    }

    fn position_of(&self, folders: &[PathBuf]) -> Option<usize> {
        self.newest_first
            .iter()
            .position(|session| session.folders == folders)
    }

    fn bring_to_front(&mut self, position: usize) -> Opened {
        let session = self.newest_first.remove(position);
        let id = session.session.clone();
        self.newest_first.insert(0, session);
        Opened {
            session: id,
            is_new: false,
        }
    }

    fn add(&mut self, folders: Vec<PathBuf>) -> Opened {
        self.opened_count += 1;
        let session = SessionId(self.opened_count.to_string());
        self.newest_first.insert(
            0,
            SessionSummary {
                session: session.clone(),
                folders,
            },
        );
        Opened {
            session,
            is_new: true,
        }
    }
}

pub fn check_folders(folders: &[PathBuf]) -> Result<(), RpcError> {
    if folders.is_empty() || folders.iter().any(|folder| !folder.is_absolute()) {
        return Err(RpcError::invalid_params("folders"));
    }
    match folders.iter().find(|folder| !folder.is_dir()) {
        Some(missing) => Err(RpcError::bad_folder(missing)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::code;
    use tako_protocol::types::BadFolderData;

    use super::*;

    fn folders(paths: &[&str]) -> Vec<PathBuf> {
        paths.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn lists_newest_first() {
        let mut sessions = Sessions::default();
        let api = sessions.open(folders(&["/repos/api"]));
        let web = sessions.open(folders(&["/repos/web"]));
        let ids: Vec<SessionId> = sessions.list().into_iter().map(|s| s.session).collect();
        assert_eq!(ids, vec![web.session, api.session]);
    }

    #[test]
    fn opening_the_same_folders_again_reuses_the_session() {
        let mut sessions = Sessions::default();
        let first = sessions.open(folders(&["/repos/api"]));
        sessions.open(folders(&["/repos/web"]));
        let again = sessions.open(folders(&["/repos/api"]));
        assert_eq!(again.session, first.session);
        assert!(!again.is_new);
        assert_eq!(sessions.count(), 2);
        assert_eq!(sessions.list()[0].session, first.session);
    }

    #[test]
    fn finds_a_sessions_folders() {
        let mut sessions = Sessions::default();
        let api = sessions.open(folders(&["/repos/api", "/repos/web"]));
        assert_eq!(
            sessions.folders(&api.session),
            Some(folders(&["/repos/api", "/repos/web"]))
        );
        assert_eq!(sessions.folders(&SessionId("9".to_string())), None);
    }

    #[test]
    fn refuses_no_folders_and_relative_folders() {
        for bad in [folders(&[]), folders(&["repos/api"])] {
            assert_eq!(check_folders(&bad).unwrap_err().code, code::INVALID_PARAMS);
        }
    }

    #[test]
    fn refuses_a_missing_folder_with_its_path() {
        let home = tempfile::tempdir().unwrap();
        let missing = home.path().join("apii");
        let error = check_folders(&[home.path().to_path_buf(), missing.clone()]).unwrap_err();
        assert_eq!(error.code, code::BAD_FOLDER);
        assert_eq!(error.data_as::<BadFolderData>().unwrap().path, missing);
    }

    #[test]
    fn refuses_a_file_as_a_folder() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let error = check_folders(&[file.path().to_path_buf()]).unwrap_err();
        assert_eq!(error.code, code::BAD_FOLDER);
    }
}
