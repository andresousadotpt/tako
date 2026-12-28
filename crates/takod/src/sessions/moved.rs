use std::path::Path;

use tako_protocol::RpcError;
use tako_protocol::agent::PermissionMode;
use tako_protocol::session::SessionRepo;
use tako_protocol::storage::RepoId;

use super::file::{ArmRecord, SessionFile};
use crate::arms::place::Place;

impl SessionFile {
    pub fn moves(&mut self, scratch: &Path, to: &Path, repo: &RepoId) {
        for folder in self.folders.iter_mut().filter(|one| *one == scratch) {
            *folder = to.to_path_buf();
        }
        self.has_scratch_folder = false;
        self.saved = self.saving.take();
        self.repos.retain(|entry| entry.folder != scratch);
        self.repos.push(SessionRepo {
            repo: repo.clone(),
            folder: to.to_path_buf(),
        });
        self.first_writes.retain(|first| first.folder != scratch);
        for arm in &mut self.arms {
            arm.moves(scratch, to, repo);
        }
        match &mut self.only_reads {
            Some(only_reads) if only_reads.folder == scratch => {
                only_reads.folder = to.to_path_buf();
            }
            Some(_) => {}
            None => {
                self.mode = self.mode.min(PermissionMode::Ask);
                self.picked_mode = false;
            }
        }
    }

    pub fn refuse_during_a_save(&self) -> Result<(), RpcError> {
        match self.saving {
            Some(_) => Err(RpcError::a_save_runs()),
            None => Ok(()),
        }
    }

    pub fn stays_in_its_scratch_folder(&mut self) {
        self.saving = None;
        for arm in &mut self.arms {
            arm.old_thread = None;
        }
    }
}

impl ArmRecord {
    fn moves(&mut self, scratch: &Path, to: &Path, repo: &RepoId) {
        if self.your_folder() != Some(scratch) {
            return;
        }
        self.place = Some(Place::YourFolder {
            your_folder: to.to_path_buf(),
        });
        self.repo = repo.clone();
        if self.agent_session.take().is_some() {
            self.old_thread.get_or_insert_default();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::arm::ArmId;
    use tako_protocol::session::{OnlyReads, WhyOnlyReads};
    use tako_protocol::types::SessionId;

    use super::*;
    use crate::sessions::file::FirstWrite;

    const SCRATCH: &str = "/home/.tako/scratch/session";
    const TO: &str = "/code/btree";
    const YOURS: &str = "/code/course";

    fn arm(name: &str, folder: &str) -> ArmRecord {
        ArmRecord {
            arm: ArmId(name.to_string()),
            agent: "fake".to_string(),
            agent_session: Some("0199a2f4".to_string()),
            old_thread: None,
            repo: RepoId(format!("folder/{name}")),
            place: Some(Place::YourFolder {
                your_folder: PathBuf::from(folder),
            }),
            merged_at: None,
            context: None,
            knowledge: None,
            queue: Vec::new(),
            model: None,
            failure: None,
            attached: None,
            before_cli: None,
            limits: None,
            rules: None,
        }
    }

    fn file() -> SessionFile {
        let folders = vec![PathBuf::from(SCRATCH), PathBuf::from(YOURS)];
        let session = SessionId("session".to_string());
        let mut file = SessionFile::new(session, PermissionMode::AcceptEdits, folders);
        file.has_scratch_folder = true;
        file.picked_mode = true;
        for (repo, folder) in [("folder/fake-1", SCRATCH), ("folder/fake-2", YOURS)] {
            file.repos.push(SessionRepo {
                repo: RepoId(repo.to_string()),
                folder: PathBuf::from(folder),
            });
        }
        file.arms = vec![arm("fake-1", SCRATCH), arm("fake-2", YOURS)];
        file.first_writes = [SCRATCH, YOURS]
            .map(|folder| FirstWrite {
                folder: PathBuf::from(folder),
                arm: ArmId("fake-1".to_string()),
                commit: "9f2c".to_string(),
                at: "2026-12-26T10:00:00Z".to_string(),
                is_said: false,
                started_again: false,
                last_write: None,
                undone: None,
            })
            .to_vec();
        file
    }

    fn moved(mut file: SessionFile) -> SessionFile {
        let repo = RepoId("local/9f2c".to_string());
        file.moves(Path::new(SCRATCH), Path::new(TO), &repo);
        file
    }

    #[test]
    fn nothing_names_the_scratch_folder_after_a_save() {
        let file = moved(file());
        assert_eq!(file.folders, [PathBuf::from(TO), PathBuf::from(YOURS)]);
        assert!(!file.has_scratch_folder);
        assert_eq!(file.folder_of(&file.arms[0].repo), Some(Path::new(TO)));
        assert_eq!(file.arms[0].your_folder(), Some(Path::new(TO)));
        assert_eq!(file.first_writes.len(), 1);
        assert_eq!(file.saving, None);
        let text = serde_saphyr::to_string(&file).unwrap();
        assert!(!text.contains(SCRATCH), "{text}");
    }

    #[test]
    fn only_the_arms_of_the_scratch_folder_start_a_new_agent_session() {
        let file = moved(file());
        let [there, elsewhere] = file.arms.as_slice() else {
            panic!("an arm is gone");
        };
        assert_eq!(there.agent_session, None);
        assert_eq!(there.old_thread.as_deref(), Some(""));
        assert_eq!(elsewhere.agent_session.as_deref(), Some("0199a2f4"));
        assert_eq!(elsewhere.old_thread, None);
    }

    #[test]
    fn arms_ask_first_and_a_stricter_mode_stays() {
        let asks = moved(file());
        assert_eq!((asks.mode, asks.picked_mode), (PermissionMode::Ask, false));
        let mut strict = file();
        strict.mode = PermissionMode::ReadOnly;
        assert_eq!(moved(strict).mode, PermissionMode::ReadOnly);
        let mut too_much = file();
        too_much.mode = PermissionMode::ReadOnly;
        too_much.only_reads = Some(OnlyReads {
            folder: PathBuf::from(SCRATCH),
            why: WhyOnlyReads::HoldsTooMuch,
        });
        let only_reads = moved(too_much).only_reads.unwrap();
        assert_eq!(only_reads.folder, Path::new(TO));
    }
}
