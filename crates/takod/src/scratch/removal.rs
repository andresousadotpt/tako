use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use tako_protocol::session::ScratchFiles;
use tako_protocol::types::SessionId;

use super::{SCRATCH, folder_of, is_a_real_folder, is_gone, loss};
use crate::layout::FOLDER_MODE;
use crate::sessions;

const DELETING: &str = ".deleting-";

#[derive(Debug, PartialEq, Eq)]
pub struct SetAside {
    folder: PathBuf,
    aside: PathBuf,
}

impl SetAside {
    pub fn take(home: &Path, session: &SessionId) -> io::Result<Option<SetAside>> {
        let set_aside = SetAside::of(home, session);
        if !is_a_real_folder(&home.join(SCRATCH)) {
            return Ok(None);
        }
        match fs::symlink_metadata(&set_aside.folder) {
            Ok(found) if found.is_dir() || found.is_symlink() => {}
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => return Ok(None),
        }
        if !is_gone(&set_aside.aside) {
            let in_the_way = format!("{} is in the way.", set_aside.aside.display());
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, in_the_way));
        }
        fs::rename(&set_aside.folder, &set_aside.aside)?;
        Ok(Some(set_aside))
    }

    fn of(home: &Path, session: &SessionId) -> SetAside {
        SetAside {
            folder: folder_of(home, session),
            aside: aside_of(home, &session.0),
        }
    }

    pub fn lost(&self) -> io::Result<Option<ScratchFiles>> {
        if !is_a_real_folder(&self.aside) {
            return Ok(None);
        }
        let lost = loss::files_in(&self.aside)?;
        Ok(lost.map(|lost| ScratchFiles {
            folder: self.folder.clone(),
            ..lost
        }))
    }

    pub fn put_back(self) {
        if let Err(error) = self.move_back() {
            tracing::warn!(%error, folder = %self.aside.display(), "can't put a scratch folder back");
        }
    }

    fn move_back(&self) -> io::Result<()> {
        if is_a_real_folder(&self.folder) {
            fs::remove_dir(&self.folder)?;
        } else if !is_gone(&self.folder) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        fs::rename(&self.aside, &self.folder)
    }

    pub fn delete(self) {
        if let Err(error) = delete_all(&self.aside) {
            tracing::warn!(%error, folder = %self.aside.display(), "can't delete a scratch folder yet");
        }
    }
}

pub fn is_being_deleted(home: &Path, session: &str) -> bool {
    !is_gone(&aside_of(home, session))
}

pub fn left_by_a_stopped_takod(home: &Path) -> Vec<SetAside> {
    let mut to_delete = Vec::new();
    for session in sessions_set_aside(home) {
        let set_aside = SetAside::of(home, &session);
        match sessions::has_a_file(home, &session) {
            Ok(true) => set_aside.put_back(),
            Ok(false) => to_delete.push(set_aside),
            Err(error) => {
                tracing::warn!(%error, folder = %set_aside.aside.display(), "can't tell if a session is gone, so its scratch folder stays");
            }
        }
    }
    to_delete
}

fn sessions_set_aside(home: &Path) -> Vec<SessionId> {
    let every_scratch_folder = home.join(SCRATCH);
    if !is_a_real_folder(&every_scratch_folder) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(every_scratch_folder) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            Some(SessionId(name.strip_prefix(DELETING)?.to_string()))
        })
        .collect()
}

fn aside_of(home: &Path, session: &str) -> PathBuf {
    home.join(SCRATCH).join(format!("{DELETING}{session}"))
}

pub fn delete_all(aside: &Path) -> io::Result<()> {
    if !is_a_real_folder(aside) {
        return fs::remove_file(aside);
    }
    if fs::remove_dir_all(aside).is_ok() {
        return Ok(());
    }
    make_deletable(aside);
    fs::remove_dir_all(aside)
}

fn make_deletable(folder: &Path) {
    let mut to_open = vec![folder.to_path_buf()];
    while let Some(folder) = to_open.pop() {
        let _ = fs::set_permissions(&folder, Permissions::from_mode(FOLDER_MODE));
        let inside = fs::read_dir(&folder).into_iter().flatten().flatten();
        to_open.extend(
            inside
                .map(|entry| entry.path())
                .filter(|path| is_a_real_folder(path)),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::super::make;
    use super::*;
    use crate::sessions::SESSIONS;

    struct Setup {
        home: tempfile::TempDir,
        folder: PathBuf,
    }

    impl Setup {
        fn new() -> Setup {
            let home = tempfile::tempdir().unwrap();
            fs::create_dir(home.path().join(SESSIONS)).unwrap();
            let folder = make(home.path(), &session()).unwrap();
            fs::write(folder.join("notes.txt"), "one").unwrap();
            Setup { home, folder }
        }

        fn take(&self) -> SetAside {
            SetAside::take(self.home.path(), &session())
                .unwrap()
                .unwrap()
        }

        fn aside(&self) -> PathBuf {
            aside_of(self.home.path(), "session")
        }

        fn write_the_session_file(&self) {
            let file = self.home.path().join(SESSIONS).join("session.yaml");
            fs::write(file, "broken").unwrap();
        }
    }

    fn session() -> SessionId {
        SessionId("session".to_string())
    }

    #[test]
    fn a_folder_set_aside_comes_back_with_its_files() {
        let setup = Setup::new();
        let set_aside = setup.take();
        assert!(!setup.folder.exists());
        assert!(is_being_deleted(setup.home.path(), "session"));
        let lost = set_aside.lost().unwrap().unwrap();
        assert_eq!((lost.folder, lost.files.len()), (setup.folder.clone(), 1));
        set_aside.put_back();
        assert_eq!(fs::read(setup.folder.join("notes.txt")).unwrap(), b"one");
        assert!(!is_being_deleted(setup.home.path(), "session"));
    }

    #[test]
    fn deletes_a_folder_that_was_made_read_only() {
        let setup = Setup::new();
        let closed = setup.folder.join("closed/inside");
        fs::create_dir_all(&closed).unwrap();
        fs::write(closed.join("a.txt"), "").unwrap();
        for folder in [&closed, &setup.folder.join("closed")] {
            fs::set_permissions(folder, Permissions::from_mode(0o500)).unwrap();
        }
        setup.take().delete();
        assert!(!setup.aside().exists());
    }

    #[test]
    fn a_link_in_place_of_the_folder_goes_and_its_target_stays() {
        let (setup, outside) = (Setup::new(), tempfile::tempdir().unwrap());
        let yours = outside.path().join("yours.txt");
        fs::write(&yours, "yours").unwrap();
        fs::remove_dir_all(&setup.folder).unwrap();
        symlink(outside.path(), &setup.folder).unwrap();
        let set_aside = setup.take();
        assert_eq!(set_aside.lost().unwrap(), None);
        set_aside.delete();
        assert!(yours.exists());
        assert!(is_gone(&setup.folder) && is_gone(&setup.aside()));
    }

    #[test]
    fn nothing_moves_when_every_scratch_folder_is_behind_a_link() {
        let (home, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        fs::create_dir(outside.path().join("session")).unwrap();
        symlink(outside.path(), home.path().join(SCRATCH)).unwrap();
        assert_eq!(SetAside::take(home.path(), &session()).unwrap(), None);
        assert!(outside.path().join("session").exists());
    }

    #[test]
    fn a_file_in_place_of_the_folder_stays() {
        let setup = Setup::new();
        fs::remove_dir_all(&setup.folder).unwrap();
        fs::write(&setup.folder, "yours").unwrap();
        assert_eq!(SetAside::take(setup.home.path(), &session()).unwrap(), None);
        assert_eq!(fs::read(&setup.folder).unwrap(), b"yours");
    }

    #[test]
    fn a_stopped_delete_is_undone_when_the_session_is_still_there() {
        let setup = Setup::new();
        setup.write_the_session_file();
        setup.take();
        assert_eq!(left_by_a_stopped_takod(setup.home.path()), []);
        assert!(setup.folder.join("notes.txt").exists());
    }

    #[test]
    fn a_stopped_delete_goes_on_when_the_session_is_gone() {
        let setup = Setup::new();
        setup.take();
        let left = left_by_a_stopped_takod(setup.home.path());
        assert_eq!(left.len(), 1);
        left.into_iter().for_each(SetAside::delete);
        assert!(is_gone(&setup.aside()) && is_gone(&setup.folder));
    }

    #[test]
    fn a_stopped_delete_waits_when_takod_cant_tell_if_the_session_is_gone() {
        let setup = Setup::new();
        setup.write_the_session_file();
        setup.take();
        let sessions = setup.home.path().join(SESSIONS);
        fs::set_permissions(&sessions, Permissions::from_mode(0o000)).unwrap();
        let left = left_by_a_stopped_takod(setup.home.path());
        fs::set_permissions(&sessions, Permissions::from_mode(0o700)).unwrap();
        assert_eq!(left, []);
        assert!(setup.aside().join("notes.txt").exists());
        assert_eq!(left_by_a_stopped_takod(setup.home.path()), []);
        assert!(setup.folder.join("notes.txt").exists());
    }

    #[test]
    fn a_folder_that_takod_cant_reach_stops_the_delete() {
        let setup = Setup::new();
        let every_scratch_folder = setup.home.path().join(SCRATCH);
        fs::set_permissions(&every_scratch_folder, Permissions::from_mode(0o000)).unwrap();
        let taken = SetAside::take(setup.home.path(), &session());
        fs::set_permissions(&every_scratch_folder, Permissions::from_mode(0o700)).unwrap();
        assert!(taken.is_err());
        assert!(setup.folder.join("notes.txt").exists());
    }

    #[test]
    fn both_stay_when_the_folder_has_new_files() {
        let setup = Setup::new();
        setup.write_the_session_file();
        setup.take();
        make(setup.home.path(), &session()).unwrap();
        fs::write(setup.folder.join("new.txt"), "").unwrap();
        assert_eq!(left_by_a_stopped_takod(setup.home.path()), []);
        assert!(setup.folder.join("new.txt").exists());
        assert!(setup.aside().join("notes.txt").exists());
    }
}
