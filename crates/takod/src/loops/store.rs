use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tako_protocol::arm::ArmId;
use tako_protocol::task::TaskId;
use tako_protocol::types::SessionId;

use super::record::{RunArmState, TaskRun};
use crate::atomic;
use crate::sessions::SESSIONS;
use crate::sessions::file::EXTENSION;
use crate::yaml;

#[derive(Debug, Default)]
pub struct Runs {
    folder: PathBuf,
    newest: Mutex<BTreeMap<SessionId, TaskRun>>,
}

impl Runs {
    pub fn new(home: &Path) -> Runs {
        Runs {
            folder: home.join(SESSIONS),
            newest: Mutex::default(),
        }
    }

    pub fn load(
        &self,
        tasks: impl Iterator<Item = (SessionId, TaskId)>,
        goes_on: impl Fn(&ArmId) -> bool,
    ) {
        for (session, task) in tasks {
            let Some(mut run) = self.read(&session, &task) else {
                continue;
            };
            if run.for_a_bot {
                continue;
            }
            if run.stop_after_a_crash(&goes_on) {
                self.write(&run);
            }
            self.newest().insert(session, run);
        }
    }

    pub fn get(&self, session: &SessionId) -> Option<TaskRun> {
        self.newest().get(session).cloned()
    }

    pub fn sessions(&self) -> Vec<SessionId> {
        self.newest().keys().cloned().collect()
    }

    pub fn session_of(&self, arm: &ArmId) -> Option<SessionId> {
        let newest = self.newest();
        let run = newest.values().find(|run| run.arm(arm).is_some())?;
        Some(run.session.clone())
    }

    pub fn session_where(&self, is_it: impl Fn(&TaskRun) -> bool) -> Option<SessionId> {
        let newest = self.newest();
        Some(newest.values().find(|run| is_it(run))?.session.clone())
    }

    pub fn arm_works(&self, arm: &ArmId, known_values: &[String]) -> Option<SessionId> {
        let session = self.session_of(arm)?;
        self.change(&session, known_values, |run| {
            let Some(own) = run.arm_mut(arm) else { return };
            own.state = RunArmState::Working;
            let stage = own.stage.clone();
            run.run.works_again_in(&stage);
        });
        Some(session)
    }

    pub fn put(&self, mut run: TaskRun, known_values: &[String]) {
        self.keep_the_reasons_of_an_open_question(&mut run);
        self.write(&run.redacted(known_values));
        self.newest().insert(run.session.clone(), run);
    }

    fn keep_the_reasons_of_an_open_question(&self, run: &mut TaskRun) {
        if run.learning.reasons.is_none() {
            let newest = self.newest();
            let before = newest.get(&run.session);
            run.learning.reasons = before.and_then(|before| before.learning.reasons.clone());
        }
    }

    pub fn forget(&self, session: &SessionId) {
        self.newest().remove(session);
    }

    pub fn change<T>(
        &self,
        session: &SessionId,
        known_values: &[String],
        change: impl FnOnce(&mut TaskRun) -> T,
    ) -> Option<T> {
        let mut newest = self.newest();
        let run = newest.get_mut(session)?;
        let result = change(run);
        self.write(&run.redacted(known_values));
        Some(result)
    }

    fn read(&self, session: &SessionId, task: &TaskId) -> Option<TaskRun> {
        let path = self.path(session, task);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    tracing::warn!(%error, path = %path.display(), "can't read a run file");
                }
                return None;
            }
        };
        yaml::parse(&path, &text)
            .inspect_err(|error| tracing::warn!(message = error.message, path = %path.display(), "can't parse a run file"))
            .ok()
            .filter(|run: &TaskRun| run.session == *session && run.task == *task)
    }

    fn write(&self, run: &TaskRun) {
        let written = serde_saphyr::to_string(run)
            .map_err(io::Error::other)
            .and_then(|text| {
                atomic::replace_file(&self.path(&run.session, &run.task), text.as_bytes())
            });
        if let Err(error) = written {
            tracing::warn!(%error, session = %run.session, "can't write a run file");
        }
    }

    fn path(&self, session: &SessionId, task: &TaskId) -> PathBuf {
        let name = format!("{}-run.{EXTENSION}", task.0);
        self.folder.join(&session.0).join(name)
    }

    fn newest(&self) -> MutexGuard<'_, BTreeMap<SessionId, TaskRun>> {
        self.newest.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
