use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tako_protocol::schedule::{RunId, RunOutcome, ScheduleId, ScheduleRun};

use crate::atomic;
use crate::json_lines;
use crate::trust::record::create_folder;

pub const SCHEDULE_RUNS: &str = "schedule-runs";
pub const RUNS_KEPT: usize = 50;
const RUNS_FILE: &str = "runs.jsonl";
const LOG_EXTENSION: &str = "log";
const STOPPED_WITH_TAKO: &str = "tako stopped during this run";

#[derive(Debug, Clone)]
pub struct RunLog {
    folder: PathBuf,
}

impl RunLog {
    pub fn new(home: &Path) -> RunLog {
        RunLog {
            folder: home.join(SCHEDULE_RUNS),
        }
    }

    pub fn newest_first(&self, schedule: &ScheduleId, live: Option<&RunId>) -> Vec<ScheduleRun> {
        let mut runs = self.read(schedule);
        runs.reverse();
        for run in &mut runs {
            if run.outcome == RunOutcome::Running && Some(&run.id) != live {
                run.outcome = RunOutcome::Failed {
                    message: STOPPED_WITH_TAKO.to_string(),
                };
            }
        }
        runs
    }

    pub fn add(&self, schedule: &ScheduleId, run: &ScheduleRun) -> io::Result<()> {
        let folder = self.folder_of(schedule);
        create_folder(&folder)?;
        json_lines::append(&folder.join(RUNS_FILE), run)?;
        self.drop_old(schedule)
    }

    pub fn path_of(&self, schedule: &ScheduleId, run: &RunId) -> PathBuf {
        let file_name = format!("{}.{LOG_EXTENSION}", run.0);
        self.folder_of(schedule).join(file_name)
    }

    pub fn create_file(&self, schedule: &ScheduleId, run: &RunId) -> io::Result<fs::File> {
        create_folder(&self.folder_of(schedule))?;
        let path = self.path_of(schedule, run);
        atomic::create_if_missing(&path, b"")?;
        fs::OpenOptions::new().append(true).open(path)
    }

    pub fn is_taken(&self, schedule: &ScheduleId, run: &RunId) -> bool {
        self.path_of(schedule, run).exists()
            || self.read(schedule).iter().any(|other| other.id == *run)
    }

    pub fn delete(&self, schedule: &ScheduleId) -> io::Result<()> {
        match fs::remove_dir_all(self.folder_of(schedule)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }

    fn read(&self, schedule: &ScheduleId) -> Vec<ScheduleRun> {
        let path = self.folder_of(schedule).join(RUNS_FILE);
        let lines: Vec<ScheduleRun> = match json_lines::read_after(&path, 0) {
            Ok(added) => added.lines,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => {
                tracing::error!(%error, path = %path.display(), "can't read the runs of a schedule");
                Vec::new()
            }
        };
        let mut runs: Vec<ScheduleRun> = Vec::new();
        for line in lines {
            match runs.iter_mut().find(|run| run.id == line.id) {
                Some(run) => *run = line,
                None => runs.push(line),
            }
        }
        runs
    }

    fn drop_old(&self, schedule: &ScheduleId) -> io::Result<()> {
        let runs = self.read(schedule);
        let Some(extra) = runs.len().checked_sub(RUNS_KEPT).filter(|extra| *extra > 0) else {
            return Ok(());
        };
        let kept = &runs[extra..];
        let mut text = String::new();
        for run in kept {
            text.push_str(&serde_json::to_string(run)?);
            text.push('\n');
        }
        let folder = self.folder_of(schedule);
        atomic::replace_file(&folder.join(RUNS_FILE), text.as_bytes())?;
        let kept: HashSet<PathBuf> = kept
            .iter()
            .map(|run| self.path_of(schedule, &run.id))
            .collect();
        for entry in fs::read_dir(&folder)?.filter_map(Result::ok) {
            let path = entry.path();
            let is_a_log = path.extension().is_some_and(|name| name == LOG_EXTENSION);
            if is_a_log && !kept.contains(&path) {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    fn folder_of(&self, schedule: &ScheduleId) -> PathBuf {
        match &schedule.repo {
            Some(repo) => self.folder.join(&repo.0).join(&schedule.name),
            None => self.folder.join(&schedule.name),
        }
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::schedule::RunCause;
    use tako_protocol::storage::RepoId;

    use super::*;

    fn schedule() -> ScheduleId {
        ScheduleId {
            repo: Some(RepoId("github.com/acme/api".to_string())),
            name: "backup".to_string(),
        }
    }

    fn run(number: usize, outcome: RunOutcome) -> ScheduleRun {
        ScheduleRun {
            id: RunId(format!("run-{number}")),
            cause: RunCause::You,
            started: "2026-12-14T09:00:00Z".to_string(),
            command: "./backup.sh".to_string(),
            folder: PathBuf::from("/repos/api"),
            outcome,
            took_ms: None,
            lost_output: false,
            seen: false,
        }
    }

    #[test]
    fn the_end_of_a_run_takes_the_place_of_its_start() {
        let home = tempfile::tempdir().unwrap();
        let log = RunLog::new(home.path());
        let ended = run(1, RunOutcome::Exited { code: 0 });
        for line in [
            run(0, RunOutcome::Exited { code: 1 }),
            run(1, RunOutcome::Running),
            ended.clone(),
        ] {
            log.add(&schedule(), &line).unwrap();
        }
        let runs = log.newest_first(&schedule(), None);
        assert_eq!(runs, [ended, run(0, RunOutcome::Exited { code: 1 })]);
        assert!(
            home.path()
                .join("schedule-runs/github.com/acme/api/backup/runs.jsonl")
                .exists()
        );
    }

    #[test]
    fn a_run_with_no_end_failed_unless_it_still_works() {
        let home = tempfile::tempdir().unwrap();
        let log = RunLog::new(home.path());
        let running = run(1, RunOutcome::Running);
        log.add(&schedule(), &running).unwrap();
        let works = log.newest_first(&schedule(), Some(&running.id));
        assert_eq!(works[0].outcome, RunOutcome::Running);
        let failed = log.newest_first(&schedule(), None);
        assert_eq!(
            failed[0].outcome,
            RunOutcome::Failed {
                message: "tako stopped during this run".to_string()
            }
        );
    }

    #[test]
    fn only_the_last_runs_stay() {
        let home = tempfile::tempdir().unwrap();
        let log = RunLog::new(home.path());
        for number in 0..RUNS_KEPT + 2 {
            let run = run(number, RunOutcome::Exited { code: 0 });
            log.create_file(&schedule(), &run.id).unwrap();
            log.add(&schedule(), &run).unwrap();
        }
        let runs = log.newest_first(&schedule(), None);
        assert_eq!(runs.len(), RUNS_KEPT);
        assert_eq!(runs[RUNS_KEPT - 1].id.0, "run-2");
        assert!(!log.path_of(&schedule(), &RunId("run-1".into())).exists());
        assert!(log.path_of(&schedule(), &RunId("run-2".into())).exists());
    }

    #[test]
    fn a_deleted_schedule_takes_its_runs_with_it() {
        let home = tempfile::tempdir().unwrap();
        let log = RunLog::new(home.path());
        log.add(&schedule(), &run(0, RunOutcome::Running)).unwrap();
        log.delete(&schedule()).unwrap();
        log.delete(&schedule()).unwrap();
        assert!(log.newest_first(&schedule(), None).is_empty());
    }
}
