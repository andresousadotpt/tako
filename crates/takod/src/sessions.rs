pub mod file;
mod moved;
pub mod name;
pub mod pull_request;
pub mod state;
pub mod title;

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use tako_protocol::RpcError;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::ArmId;
use tako_protocol::ask::FirstMessage;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::types::{SessionId, SessionSummary, WaitsFor};

use self::file::{ArmRecord, SessionFile};
use self::pull_request::PullRequestRecord;
use self::state::States;
use crate::arms::holder::Holder;
use crate::bots::record::BotRecord;
use crate::scratch;

pub const SESSIONS: &str = "sessions";
pub const DEFAULT_MODE: PermissionMode = PermissionMode::AcceptEdits;
const LOOP_FOR_AN_ERROR: &str = "debug";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedArm {
    pub session: SessionId,
    pub arm: ArmId,
    pub holder: Holder,
    pub your_folder: Option<PathBuf>,
    pub before_cli: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub session: SessionId,
    pub is_new: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakenOut {
    pub file: SessionFile,
    position: usize,
}

#[derive(Debug)]
pub struct NewBotRun {
    pub record: BotRecord,
    pub mode: PermissionMode,
    pub folder: Option<PathBuf>,
}

#[derive(Debug, Default)]
pub struct Sessions {
    home: PathBuf,
    folder: PathBuf,
    newest_first: Vec<SessionFile>,
}

impl Sessions {
    pub fn new(home: &Path) -> Sessions {
        Sessions {
            home: home.to_path_buf(),
            folder: home.join(SESSIONS),
            newest_first: Vec::new(),
        }
    }

    pub fn load(&mut self) {
        let mut read = file::read_all(&self.folder);
        read.sort_by_key(|(_, modified)| Reverse(*modified));
        self.newest_first = read.into_iter().map(|(session, _)| session).collect();
    }

    pub fn open(&mut self, folders: Vec<PathBuf>, mode: PermissionMode) -> io::Result<Opened> {
        match self.position_of(&folders) {
            Some(position) => Ok(self.bring_to_front(position)),
            None => self.open_new(folders, mode),
        }
    }

    pub fn open_new(&mut self, folders: Vec<PathBuf>, mode: PermissionMode) -> io::Result<Opened> {
        self.add(SessionFile::new(self.free_id(&folders), mode, folders))
    }

    pub fn open_with_no_folder(&mut self, mode: PermissionMode) -> io::Result<Opened> {
        let new = self.new_file_with_no_folder(mode)?;
        self.add(new)
    }

    pub fn open_for_a_bot(&mut self, new: NewBotRun) -> io::Result<Opened> {
        let NewBotRun {
            mut record,
            mode,
            folder,
        } = new;
        let wanted = format!("{}-{}", record.bot.name, record.run);
        let session = self.free_name(&wanted);
        let run = session.0.strip_prefix(&format!("{}-", record.bot.name));
        record.run = run.unwrap_or(&session.0).to_string();
        let mut file = match folder {
            Some(folder) => SessionFile::new(session, mode, vec![folder]),
            None => self.new_file_in_a_scratch_folder(session, mode)?,
        };
        file.title = Some(record.bot.name.clone());
        file.picked_mode = true;
        file.bot = Some(record);
        self.add(file)
    }

    fn new_file_with_no_folder(&self, mode: PermissionMode) -> io::Result<SessionFile> {
        self.new_file_in_a_scratch_folder(self.free_id(&[]), mode)
    }

    fn new_file_in_a_scratch_folder(
        &self,
        session: SessionId,
        mode: PermissionMode,
    ) -> io::Result<SessionFile> {
        let folder = scratch::make(&self.home, &session)?;
        let mut new = SessionFile::new(session, mode, vec![folder]);
        new.has_scratch_folder = true;
        Ok(new)
    }

    pub fn open_with_first_message(
        &mut self,
        folder: Option<PathBuf>,
        mode: PermissionMode,
        first_message: FirstMessage,
        title: Option<String>,
    ) -> io::Result<Opened> {
        let mut new = match folder {
            Some(folder) => {
                let folders = vec![folder];
                SessionFile::new(self.free_id(&folders), mode, folders)
            }
            None => self.new_file_with_no_folder(mode)?,
        };
        new.first_message = Some(first_message);
        new.loop_name = Some(LOOP_FOR_AN_ERROR.to_string());
        new.error_title = title;
        self.add(new)
    }

    pub fn open_for_a_pull_request(
        &mut self,
        link: PullRequestLink,
        mode: PermissionMode,
    ) -> io::Result<Opened> {
        let id = self.free_id(&[PathBuf::from(link.repo_name())]);
        let mut new = SessionFile::new(id, mode, Vec::new());
        new.pull_request = Some(PullRequestRecord::new(link));
        self.add(new)
    }

    pub fn newest_first(&self) -> &[SessionFile] {
        &self.newest_first
    }

    pub fn last_used(&self) -> BTreeMap<PathBuf, u64> {
        let mut last_used = BTreeMap::new();
        for file in &self.newest_first {
            let Some(changed) = self.changed_at(&file.session) else {
                continue;
            };
            let scratch = scratch::own_folder(&self.home, file);
            for folder in file
                .folders
                .iter()
                .filter(|one| Some(*one) != scratch.as_ref())
            {
                let newest = last_used.entry(folder.clone()).or_insert(changed);
                *newest = changed.max(*newest);
            }
        }
        last_used
    }

    fn changed_at(&self, session: &SessionId) -> Option<u64> {
        let changed = fs::metadata(file::path(&self.folder, session))
            .and_then(|metadata| metadata.modified())
            .ok()?;
        Some(changed.duration_since(UNIX_EPOCH).ok()?.as_secs())
    }

    pub fn count(&self) -> u32 {
        u32::try_from(self.yours().count()).unwrap_or(u32::MAX)
    }

    pub fn yours(&self) -> impl Iterator<Item = &SessionFile> {
        self.newest_first.iter().filter(|file| file.is_yours())
    }

    pub fn of_bots(&self) -> impl Iterator<Item = &SessionFile> {
        self.newest_first.iter().filter(|file| !file.is_yours())
    }

    pub fn get(&self, session: &SessionId) -> Option<&SessionFile> {
        self.newest_first
            .iter()
            .find(|file| file.session == *session)
    }

    pub fn your_folders_of<'a>(&self, file: &'a SessionFile) -> Vec<&'a PathBuf> {
        let scratch = scratch::own_folder(&self.home, file);
        let is_yours = |folder: &&PathBuf| Some(*folder) != scratch.as_ref();
        file.folders.iter().filter(is_yours).collect()
    }

    pub fn with_worktree(&self, worktree: &Path) -> Option<&SessionFile> {
        self.newest_first.iter().find(|file| file.shows(worktree))
    }

    pub fn folders(&self, session: &SessionId) -> Option<Vec<PathBuf>> {
        self.get(session).map(|file| file.folders.clone())
    }

    pub fn ids(&self) -> Vec<SessionId> {
        self.newest_first
            .iter()
            .map(|file| file.session.clone())
            .collect()
    }

    pub fn list(&self, states: &States) -> Vec<SessionSummary> {
        self.yours()
            .map(|file| {
                let standing = state::of(states, &file.session);
                SessionSummary {
                    session: file.session.clone(),
                    title: title::of(file),
                    folders: file.folders.clone(),
                    scratch: scratch::own_folder(&self.home, file),
                    state: standing.state,
                    waits_for: standing.waits_for,
                    pull_requests_ended: standing.pull_requests_ended,
                }
            })
            .collect()
    }

    pub fn session_of(&self, arm: &ArmId) -> Option<SessionId> {
        self.newest_first
            .iter()
            .find(|file| file.arm(arm).is_some())
            .map(|file| file.session.clone())
    }

    pub fn arm_ids(&self) -> impl Iterator<Item = &ArmId> {
        self.newest_first
            .iter()
            .flat_map(|file| file.arms.iter().map(|record| &record.arm))
    }

    pub fn attached_arms(&self) -> Vec<AttachedArm> {
        let mut attached = Vec::new();
        for file in &self.newest_first {
            let in_session = |record: &ArmRecord| {
                Some(AttachedArm {
                    session: file.session.clone(),
                    arm: record.arm.clone(),
                    holder: record.attached?,
                    your_folder: record.your_folder().map(Path::to_path_buf),
                    before_cli: record.before_cli.clone(),
                })
            };
            attached.extend(file.arms.iter().filter_map(in_session));
        }
        attached
    }

    pub fn with_a_failed_arm(&self) -> impl Iterator<Item = (&SessionId, WaitsFor)> {
        self.newest_first
            .iter()
            .filter(|file| file.arms.iter().any(|record| record.failure.is_some()))
            .map(|file| (&file.session, WaitsFor::Failed))
    }

    pub fn record(&self, arm: &ArmId) -> Option<(&SessionFile, &ArmRecord)> {
        self.newest_first
            .iter()
            .find_map(|file| file.arm(arm).map(|record| (file, record)))
    }

    pub fn change_arm(
        &mut self,
        arm: &ArmId,
        change: impl FnOnce(&mut ArmRecord),
    ) -> Option<SessionFile> {
        let session = self.session_of(arm)?;
        self.change(&session, |file| {
            if let Some(record) = file.arm_mut(arm) {
                change(record);
            }
        })
    }

    pub fn change(
        &mut self,
        session: &SessionId,
        change: impl FnOnce(&mut SessionFile),
    ) -> Option<SessionFile> {
        let file = self
            .newest_first
            .iter_mut()
            .find(|file| file.session == *session)?;
        change(file);
        if let Err(error) = file::write(&self.folder, file) {
            tracing::warn!(%error, session = %file.session, "can't write a session file");
        }
        Some(file.clone())
    }

    pub fn change_if_written(
        &mut self,
        session: &SessionId,
        change: impl FnOnce(&mut SessionFile),
    ) -> Option<io::Result<SessionFile>> {
        let file = self
            .newest_first
            .iter_mut()
            .find(|file| file.session == *session)?;
        let mut changed = file.clone();
        change(&mut changed);
        Some(file::write(&self.folder, &changed).map(|()| {
            file.clone_from(&changed);
            changed
        }))
    }

    pub fn take_out(&mut self, session: &SessionId) -> Option<TakenOut> {
        let position = self
            .newest_first
            .iter()
            .position(|file| file.session == *session)?;
        Some(TakenOut {
            file: self.newest_first.remove(position),
            position,
        })
    }

    pub fn put_back(&mut self, taken: TakenOut) {
        let position = taken.position.min(self.newest_first.len());
        self.newest_first.insert(position, taken.file);
    }

    pub fn delete_file(&self, session: &SessionId) -> io::Result<()> {
        ok_if_missing(fs::remove_file(file::path(&self.folder, session)))
    }

    fn position_of(&self, folders: &[PathBuf]) -> Option<usize> {
        self.newest_first.iter().position(|session| {
            session.folders == folders
                && session.is_yours()
                && session.first_message.is_none()
                && session.pull_request.is_none()
        })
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

    fn add(&mut self, new: SessionFile) -> io::Result<Opened> {
        file::write(&self.folder, &new).inspect_err(|_| {
            if let Some(empty) = scratch::own_folder(&self.home, &new) {
                let _ = fs::remove_dir(empty);
            }
        })?;
        let session = new.session.clone();
        self.newest_first.insert(0, new);
        Ok(Opened {
            session,
            is_new: true,
        })
    }

    fn free_id(&self, folders: &[PathBuf]) -> SessionId {
        let wanted = folders.first().map_or_else(
            || name::FALLBACK.to_string(),
            |folder| name::from_folder(folder),
        );
        self.free_name(&wanted)
    }

    fn free_name(&self, wanted: &str) -> SessionId {
        SessionId(name::unique(wanted, |candidate| self.is_taken(candidate)))
    }

    fn is_taken(&self, candidate: &str) -> bool {
        let id = SessionId(candidate.to_string());
        self.get(&id).is_some()
            || file::path(&self.folder, &id).exists()
            || self.folder.join(candidate).exists()
            || scratch::is_taken(&self.home, &id)
    }
}

pub fn has_a_file(home: &Path, session: &SessionId) -> io::Result<bool> {
    match file::path(&home.join(SESSIONS), session).symlink_metadata() {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn ok_if_missing(deleted: io::Result<()>) -> io::Result<()> {
    match deleted {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        deleted => deleted,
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
    use std::time::Duration;

    use tako_protocol::code;
    use tako_protocol::types::BadFolderData;

    use super::*;

    fn folders(paths: &[&str]) -> Vec<PathBuf> {
        paths.iter().map(PathBuf::from).collect()
    }

    fn sessions(home: &Path) -> Sessions {
        fs::create_dir_all(home.join(SESSIONS)).unwrap();
        Sessions::new(home)
    }

    fn loop_of<'a>(sessions: &'a Sessions, session: &SessionId) -> Option<&'a str> {
        sessions.get(session)?.loop_name.as_deref()
    }

    fn open(sessions: &mut Sessions, paths: &[&str]) -> Opened {
        sessions.open(folders(paths), DEFAULT_MODE).unwrap()
    }

    #[test]
    fn lists_newest_first() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let api = open(&mut sessions, &["/repos/api"]);
        let web = open(&mut sessions, &["/repos/web"]);
        let ids: Vec<SessionId> = sessions
            .list(&States::new())
            .into_iter()
            .map(|s| s.session)
            .collect();
        assert_eq!(ids, vec![web.session, api.session]);
    }

    #[test]
    fn a_new_session_keeps_its_mode_in_its_file() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let api = sessions
            .open(folders(&["/repos/api"]), PermissionMode::Ask)
            .unwrap();
        let mut again = Sessions::new(home.path());
        again.load();
        assert_eq!(again.get(&api.session).unwrap().mode, PermissionMode::Ask);
    }

    fn retitle(title: &'static str) -> impl FnOnce(&mut SessionFile) {
        |file| file.title = Some(title.to_string())
    }

    #[test]
    fn a_title_that_cant_be_written_changes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let api = open(&mut sessions, &["/repos/api"]).session;
        let renamed = sessions.change_if_written(&api, retitle("Retry"));
        assert_eq!(renamed.unwrap().unwrap().title.as_deref(), Some("Retry"));
        fs::remove_dir_all(home.path().join(SESSIONS)).unwrap();
        fs::write(home.path().join(SESSIONS), "").unwrap();
        let failed = sessions.change_if_written(&api, retitle("Sync"));
        assert!(failed.unwrap().is_err());
        let kept = sessions.get(&api).unwrap().title.as_deref();
        assert_eq!(kept, Some("Retry"));
    }

    #[test]
    fn names_a_session_from_its_first_folder() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let api = open(&mut sessions, &["/repos/api"]);
        let second = open(&mut sessions, &["/repos/api", "/repos/web"]);
        let app = open(&mut sessions, &["/repos/My App!"]);
        assert_eq!(api.session.0, "api");
        assert_eq!(second.session.0, "api-2");
        assert_eq!(app.session.0, "my-app");
    }

    #[test]
    fn opening_the_same_folders_again_reuses_the_session() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let first = open(&mut sessions, &["/repos/api"]);
        open(&mut sessions, &["/repos/web"]);
        let again = open(&mut sessions, &["/repos/api"]);
        assert_eq!(again.session, first.session);
        assert!(!again.is_new);
        assert_eq!(sessions.count(), 2);
        assert_eq!(sessions.list(&States::new())[0].session, first.session);
    }

    #[test]
    fn a_new_session_never_reuses_one_with_the_same_folders() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let first = open(&mut sessions, &["/repos/api"]);
        let new = sessions
            .open_new(folders(&["/repos/api"]), DEFAULT_MODE)
            .unwrap();
        assert!(new.is_new);
        assert_ne!(new.session, first.session);
        assert_eq!(sessions.count(), 2);
        assert_eq!(open(&mut sessions, &["/repos/api"]).session, new.session);
    }

    #[test]
    fn a_session_with_a_first_message_is_new_and_isnt_reused() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let api = open(&mut sessions, &["/repos/api"]);
        let first_message = FirstMessage {
            text: "Fix it.".to_string(),
            removed: 0,
        };
        let asking = sessions
            .open_with_first_message(
                Some(PathBuf::from("/repos/api")),
                DEFAULT_MODE,
                first_message,
                None,
            )
            .unwrap();
        assert_eq!(asking.session.0, "api-2");
        assert!(asking.is_new);
        assert_eq!(loop_of(&sessions, &asking.session), Some("debug"));
        assert_eq!(loop_of(&sessions, &api.session), None);
        assert_eq!(open(&mut sessions, &["/repos/api"]).session, api.session);
        sessions.change(&asking.session, |file| file.first_message = None);
        sessions.change(&api.session, |file| {
            file.folders.push(PathBuf::from("/repos/web"));
        });
        assert_eq!(open(&mut sessions, &["/repos/api"]).session, asking.session);
    }

    #[test]
    fn writes_a_session_file_and_loads_it_again() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let api = open(&mut sessions, &["/repos/api", "/repos/web"]);
        assert!(home.path().join("sessions/api.yaml").is_file());
        let mut loaded = Sessions::new(home.path());
        loaded.load();
        assert_eq!(
            loaded.folders(&api.session),
            Some(folders(&["/repos/api", "/repos/web"]))
        );
    }

    fn set_changed_at(home: &Path, session: &SessionId, seconds: u64) {
        let path = file::path(&home.join(SESSIONS), session);
        let changed = UNIX_EPOCH + Duration::from_secs(seconds);
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(changed).unwrap();
    }

    #[test]
    fn a_folder_was_last_used_when_its_newest_session_file_changed() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let old = open(&mut sessions, &["/repos/api", "/repos/web"]);
        let new = open(&mut sessions, &["/repos/api"]);
        set_changed_at(home.path(), &old.session, 1_000);
        set_changed_at(home.path(), &new.session, 2_000);
        let expected = BTreeMap::from([
            (PathBuf::from("/repos/api"), 2_000),
            (PathBuf::from("/repos/web"), 1_000),
        ]);
        assert_eq!(sessions.last_used(), expected);

        set_changed_at(home.path(), &old.session, 3_000);
        assert_eq!(sessions.last_used()[Path::new("/repos/api")], 3_000);
    }

    #[test]
    fn a_session_with_no_file_has_no_last_used_folder() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let opened = open(&mut sessions, &["/repos/api"]);
        sessions.delete_file(&opened.session).unwrap();
        assert!(sessions.last_used().is_empty());
    }

    #[test]
    fn a_name_with_a_session_file_is_taken() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        fs::write(home.path().join("sessions/api.yaml"), "not a session").unwrap();
        assert_eq!(open(&mut sessions, &["/repos/api"]).session.0, "api-2");
    }

    #[test]
    fn a_name_with_a_folder_of_old_tasks_is_taken() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        fs::create_dir(home.path().join("sessions/api")).unwrap();
        assert_eq!(open(&mut sessions, &["/repos/api"]).session.0, "api-2");
    }

    #[test]
    fn each_session_with_no_folder_gets_its_own_scratch_folder() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        for name in ["session", "session-2"] {
            let opened = sessions.open_with_no_folder(DEFAULT_MODE).unwrap();
            let file = sessions.get(&opened.session).unwrap();
            let folder = home.path().join("scratch").join(name);
            assert_eq!(opened.session.0, name);
            assert_eq!(scratch::own_folder(home.path(), file), Some(folder.clone()));
            assert_eq!(file.folders, [folder]);
        }
        assert!(sessions.last_used().is_empty());
    }

    #[test]
    fn a_session_with_no_file_leaves_no_scratch_folder() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = Sessions::new(home.path());
        fs::write(home.path().join(SESSIONS), "not a folder").unwrap();
        assert!(sessions.open_with_no_folder(DEFAULT_MODE).is_err());
        let message = FirstMessage {
            text: "The arm failed.".to_string(),
            removed: 0,
        };
        let asked = sessions.open_with_first_message(None, DEFAULT_MODE, message, None);
        assert!(asked.is_err());
        assert!(!home.path().join("scratch/session").exists());
    }

    #[test]
    fn a_name_with_an_old_scratch_folder_is_taken() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        fs::create_dir_all(home.path().join("scratch/api")).unwrap();
        fs::create_dir(home.path().join("scratch/.deleting-api-2")).unwrap();
        assert_eq!(open(&mut sessions, &["/repos/api"]).session.0, "api-3");
    }

    #[test]
    fn adding_a_folder_keeps_the_name() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let api = open(&mut sessions, &["/repos/api"]);
        sessions.change(&api.session, |file| {
            file.folders.push(PathBuf::from("/repos/web"));
        });
        let file = sessions.get(&api.session).unwrap();
        assert_eq!(file.session.0, "api");
        assert_eq!(file.folders, folders(&["/repos/api", "/repos/web"]));
    }

    #[test]
    fn finds_a_sessions_folders() {
        let home = tempfile::tempdir().unwrap();
        let mut sessions = sessions(home.path());
        let api = open(&mut sessions, &["/repos/api", "/repos/web"]);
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
