use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_platform::running::look_up;

use super::leftovers;
use super::policy::{COPY, TestFolders};
use crate::acp::group::Group;
use crate::layout::FOLDER_MODE;
use crate::scratch::removal::delete_all;
use crate::trust::record::create_folder;

pub const TRIES: &str = "tries";
const LEADER: &str = "leader.json";

#[derive(Debug, PartialEq, Eq)]
pub struct Room(PathBuf);

#[derive(Debug, Serialize, Deserialize)]
struct Leader {
    process: u32,
    started_micros: u64,
}

impl Room {
    pub fn new(folders: &TestFolders) -> io::Result<Room> {
        let room = Room(folders.own.clone());
        let make = |folder: &Path| DirBuilder::new().mode(FOLDER_MODE).create(folder);
        for folder in [folders.copy(), folders.tmp(), folders.empty_home()] {
            if let Err(error) = make(&folder) {
                room.delete();
                return Err(error);
            }
        }
        Ok(room)
    }

    pub fn free_folder(tako_home: &Path) -> io::Result<PathBuf> {
        let every_room = tako_home.join(TRIES);
        create_folder(&every_room)?;
        let folder = tempfile::Builder::new().prefix("").tempdir_in(every_room)?;
        Ok(folder.keep())
    }

    pub fn keep_the_leader(&self, process: u32, started_micros: u64) {
        let leader = Leader {
            process,
            started_micros,
        };
        let kept = serde_json::to_vec(&leader)
            .map_err(io::Error::from)
            .and_then(|text| fs::write(self.0.join(LEADER), text));
        if let Err(error) = kept {
            tracing::warn!(%error, "can't keep which process runs a practice test");
        }
    }

    pub fn delete(self) {
        if let Err(error) = delete_all(&self.0) {
            tracing::warn!(%error, folder = %self.0.display(), "can't delete the copy of a practice test yet");
        }
    }

    fn group_still_running(&self) -> Option<Group> {
        let text = fs::read(self.0.join(LEADER)).ok()?;
        let leader: Leader = serde_json::from_slice(&text).ok()?;
        let now = look_up(leader.process).ok()??;
        let is_the_same = now.started_micros == leader.started_micros;
        let process = libc::pid_t::try_from(leader.process).ok()?;
        is_the_same.then(|| Group::led_by(process))
    }
}

pub fn left_by_a_stopped_takod(tako_home: &Path) -> Vec<Room> {
    let entries = fs::read_dir(tako_home.join(TRIES)).into_iter().flatten();
    entries
        .filter_map(|entry| Some(Room(entry.ok()?.path())))
        .collect()
}

pub async fn clear(rooms: Vec<Room>) {
    for room in rooms {
        if let Some(group) = room.group_still_running() {
            group.end_leftovers().await;
        }
        leftovers::end_what_a_crash_left(&room.0.join(COPY), &room.0).await;
        let _ = tokio::task::spawn_blocking(|| room.delete()).await;
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    fn room_in(tako_home: &Path) -> (Room, TestFolders) {
        let folders = TestFolders {
            home: tako_home.to_path_buf(),
            tako_home: tako_home.to_path_buf(),
            own: Room::free_folder(tako_home).unwrap(),
            repo_folders: Vec::new(),
        };
        (Room::new(&folders).unwrap(), folders)
    }

    #[tokio::test]
    async fn a_restart_clears_what_a_stopped_takod_left() {
        let home = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("kept"), "yours").unwrap();
        let (_, folders) = room_in(home.path());
        symlink(outside.path(), folders.copy().join("link")).unwrap();
        let closed = folders.copy().join("closed");
        fs::create_dir(&closed).unwrap();
        fs::write(closed.join("file"), "").unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
        let left = left_by_a_stopped_takod(home.path());
        assert_eq!(left.len(), 1);
        clear(left).await;
        assert!(!folders.own.exists());
        assert!(outside.path().join("kept").exists());
        assert_eq!(left_by_a_stopped_takod(home.path()), []);
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_restart_ends_a_test_that_still_runs() {
        use std::os::unix::process::CommandExt;
        let home = tempfile::tempdir().unwrap();
        let (room, folders) = room_in(home.path());
        let script = "trap '' TERM; while true; do sleep 1; done";
        let mut child = std::process::Command::new("/bin/bash")
            .args(["-c", script])
            .process_group(0)
            .spawn()
            .unwrap();
        let started = look_up(child.id()).unwrap().unwrap().started_micros;
        room.keep_the_leader(child.id(), started);
        clear(left_by_a_stopped_takod(home.path())).await;
        assert_eq!(look_up(child.id()).unwrap(), None);
        child.wait().unwrap();
        assert!(!folders.own.exists());
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_process_that_got_the_id_of_an_old_test_stays() {
        let home = tempfile::tempdir().unwrap();
        let (room, _) = room_in(home.path());
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        room.keep_the_leader(child.id(), 1);
        clear(left_by_a_stopped_takod(home.path())).await;
        assert!(look_up(child.id()).unwrap().is_some());
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
