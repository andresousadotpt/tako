use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use tako_protocol::task::{Task, TaskId};
use tako_protocol::types::SessionId;

use crate::atomic;
use crate::layout::FOLDER_MODE;
use crate::sessions::file::EXTENSION;
use crate::sessions::ok_if_missing;
use crate::yaml;

const PREFIX: &str = "task-";

pub fn task_id(number: u32) -> TaskId {
    TaskId(format!("{PREFIX}{number}"))
}

pub fn write(sessions: &Path, task: &Task, number: u32) {
    if let Err(error) = try_write(sessions, task, number) {
        tracing::warn!(%error, session = %task.session, task = task.task.0, "can't write a task file");
    }
}

pub fn newest_number(sessions: &Path, session: &SessionId) -> Option<u32> {
    fs::read_dir(folder(sessions, session))
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| number_of(&entry.path()))
        .max()
}

pub fn read(sessions: &Path, session: &SessionId, number: u32) -> Option<Task> {
    let path = path(sessions, session, number);
    let text = fs::read_to_string(&path)
        .inspect_err(
            |error| tracing::warn!(%error, path = %path.display(), "can't read a task file"),
        )
        .ok()?;
    let task: Task = yaml::parse(&path, &text)
        .inspect_err(|error| tracing::warn!(message = error.message, path = %path.display(), "can't parse a task file"))
        .ok()?;
    if task.session != *session || task.task != task_id(number) {
        tracing::warn!(path = %path.display(), "a task file names another session or task");
        return None;
    }
    Some(task)
}

pub fn remove_folder(sessions: &Path, session: &SessionId) -> io::Result<()> {
    ok_if_missing(fs::remove_dir_all(folder(sessions, session)))
}

fn try_write(sessions: &Path, task: &Task, number: u32) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(folder(sessions, &task.session))?;
    let text = serde_saphyr::to_string(task).map_err(io::Error::other)?;
    atomic::replace_file(&path(sessions, &task.session, number), text.as_bytes())
}

fn folder(sessions: &Path, session: &SessionId) -> PathBuf {
    sessions.join(&session.0)
}

fn path(sessions: &Path, session: &SessionId, number: u32) -> PathBuf {
    folder(sessions, session).join(format!("{PREFIX}{number}.{EXTENSION}"))
}

fn number_of(path: &Path) -> Option<u32> {
    let is_yaml = path.extension().is_some_and(|found| found == EXTENSION);
    let name = path.file_stem()?.to_str()?;
    name.strip_prefix(PREFIX)?.parse().ok().filter(|_| is_yaml)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use tako_protocol::task::ArmOff;
    use tako_testkit::{SAMPLE_TASKS, sample_task};

    use super::*;

    fn retry() -> SessionId {
        SessionId("retry".to_string())
    }

    #[test]
    fn each_sample_reads_and_writes_back_the_same() {
        for name in SAMPLE_TASKS {
            let sessions = tempfile::tempdir().unwrap();
            let sample = sample_task(name);
            write(sessions.path(), &sample, 1);
            assert_eq!(read(sessions.path(), &retry(), 1), Some(sample), "{name}");
        }
    }

    #[test]
    fn an_arm_that_a_repo_turned_off_keeps_the_repo() {
        let sessions = tempfile::tempdir().unwrap();
        let mut task = sample_task("plan-waiting");
        let skeptic = &mut task.plan.as_mut().unwrap().arms[5];
        skeptic.off = Some(ArmOff::Repo(skeptic.repos[0].clone()));
        write(sessions.path(), &task, 1);
        assert_eq!(read(sessions.path(), &retry(), 1), Some(task));
    }

    #[test]
    fn the_folder_of_a_session_is_private() {
        let sessions = tempfile::tempdir().unwrap();
        write(sessions.path(), &sample_task("plan-waiting"), 1);
        let folder = fs::metadata(sessions.path().join("retry")).unwrap();
        assert_eq!(folder.permissions().mode() & 0o777, FOLDER_MODE);
        assert!(sessions.path().join("retry/task-1.yaml").is_file());
    }

    #[test]
    fn the_newest_task_has_the_highest_number() {
        let sessions = tempfile::tempdir().unwrap();
        assert_eq!(newest_number(sessions.path(), &retry()), None);
        let folder = sessions.path().join("retry");
        fs::create_dir(&folder).unwrap();
        for name in ["task-2.yaml", "task-10.yaml", "task-11.txt", "notes.yaml"] {
            fs::write(folder.join(name), "").unwrap();
        }
        assert_eq!(newest_number(sessions.path(), &retry()), Some(10));
    }

    #[test]
    fn a_file_under_another_name_isnt_read() {
        let sessions = tempfile::tempdir().unwrap();
        write(sessions.path(), &sample_task("plan-waiting"), 2);
        assert_eq!(read(sessions.path(), &retry(), 2), None);
    }

    #[test]
    fn a_broken_file_isnt_read_and_stays() {
        let sessions = tempfile::tempdir().unwrap();
        let folder = sessions.path().join("retry");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("task-1.yaml"), "task: [").unwrap();
        assert_eq!(read(sessions.path(), &retry(), 1), None);
        assert_eq!(
            fs::read_to_string(folder.join("task-1.yaml")).unwrap(),
            "task: ["
        );
    }
}
