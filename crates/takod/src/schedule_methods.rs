use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::definition::NewDefinitionPlace;
use tako_protocol::schedule::{
    CronRead, RUNS_IN_A_ROW, RunCause, RunId, Schedule, ScheduleAddParams, ScheduleAdded,
    ScheduleContent, ScheduleFields, ScheduleId, ScheduleList, ScheduleLog, SchedulePlace,
    ScheduleRun, ScheduleRuns, ScheduleStarted,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::Empty;

use crate::cron::Cron;
use crate::daemon::Daemon;
use crate::definition_methods::{self, NewFile, invalid};
use crate::definitions::new_file::FileText;
use crate::definitions::schedule::{SCHEDULES, ScheduleYaml, check_folder, check_name, check_run};
use crate::params::field;
use crate::schedules::found::{self, Found};
use crate::schedules::{self, run};
use crate::session_methods::in_background;
use crate::trust::files::TAKO_FOLDER;
use crate::trust::record;
use crate::{definitions, repo_settings, storage, switches, trust_methods};

const MOST_LINES: usize = 400;
const MOST_BYTES: usize = 128 * 1024;

pub async fn list(daemon: Arc<Daemon>) -> Result<ScheduleList, RpcError> {
    let all = found::all(&daemon).await;
    let schedules = in_background(move || {
        let schedules = all.schedules.into_iter();
        schedules.map(|found| shown(&daemon, found)).collect()
    })
    .await?;
    Ok(ScheduleList {
        schedules,
        not_trusted: all.to_review,
    })
}

fn shown(daemon: &Daemon, found: Found) -> Schedule {
    let now = daemon.config().clock.now();
    let next = found.runs_at().and_then(|cron| cron.next_after(&now));
    let mut last_runs = runs_of(daemon, &found.id);
    last_runs.truncate(RUNS_IN_A_ROW);
    Schedule {
        next: next.map(|next| next.timestamp().to_string()),
        content: match found.read {
            Ok(read) => ScheduleContent::Fields(ScheduleFields {
                when: read.cron.words(),
                cron: read.cron.line().to_string(),
                run: read.run,
            }),
            Err(error) => ScheduleContent::Error(error),
        },
        id: found.id,
        path: found.path,
        folder: found.folder,
        on: found.on,
        last_runs,
    }
}

pub fn runs_of(daemon: &Daemon, schedule: &ScheduleId) -> Vec<ScheduleRun> {
    let live = run::live_run(daemon, schedule).map(|run| run.id);
    daemon
        .schedules()
        .log()
        .newest_first(schedule, live.as_ref())
}

pub async fn runs(daemon: Arc<Daemon>, params: Option<Value>) -> Result<ScheduleRuns, RpcError> {
    let found = find(&daemon, params.as_ref()).await?;
    let runs = in_background(move || runs_of(&daemon, &found.id)).await?;
    Ok(ScheduleRuns { runs })
}

pub async fn log(daemon: Arc<Daemon>, params: Option<Value>) -> Result<ScheduleLog, RpcError> {
    let run: RunId = field(params.as_ref(), "run")?;
    let found = find(&daemon, params.as_ref()).await?;
    in_background(move || {
        let text = text_of(&daemon, &found.id, &run)?;
        let shown = last_lines(&text);
        Ok(ScheduleLog {
            earlier_lines: text.lines().count() - shown.lines().count(),
            text: shown.to_string(),
            path: daemon.schedules().log().path_of(&found.id, &run),
        })
    })
    .await?
}

pub fn text_of(daemon: &Daemon, schedule: &ScheduleId, run: &RunId) -> Result<String, RpcError> {
    if !runs_of(daemon, schedule).iter().any(|one| one.id == *run) {
        return Err(RpcError::not_found("run", &run.0));
    }
    let end = run::end_of_the_output(daemon, schedule, run);
    let path = daemon.schedules().log().path_of(schedule, run);
    let mut text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(RpcError::internal(error.to_string())),
    };
    if let Some(end) = end {
        text.push_str(&end.text());
    }
    Ok(text)
}

fn last_lines(text: &str) -> &str {
    let first_line = text
        .rmatch_indices('\n')
        .map(|(end, _)| end + 1)
        .filter(|start| *start < text.len())
        .nth(MOST_LINES - 1)
        .unwrap_or_default();
    let fits = text.len().saturating_sub(MOST_BYTES);
    if first_line >= fits {
        return &text[first_line..];
    }
    let after = text.as_bytes()[fits..]
        .iter()
        .position(|byte| *byte == b'\n');
    &text[after.map_or(text.len(), |end| fits + end + 1)..]
}

pub async fn saw_run(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let run: RunId = field(params.as_ref(), "run")?;
    let found = find(&daemon, params.as_ref()).await?;
    let marking = Arc::clone(&daemon);
    in_background(move || mark_as_seen(&marking, &found.id, &run)).await??;
    schedules::changed(&daemon);
    Ok(Empty {})
}

fn mark_as_seen(daemon: &Daemon, schedule: &ScheduleId, run: &RunId) -> Result<(), RpcError> {
    let mut runs = runs_of(daemon, schedule).into_iter();
    let run = runs
        .find(|one| one.id == *run)
        .ok_or_else(|| RpcError::not_found("run", &run.0))?;
    if run.seen || !run.outcome.has_failed() {
        return Ok(());
    }
    let seen = ScheduleRun { seen: true, ..run };
    let log = daemon.schedules().log();
    log.add(schedule, &seen)
        .map_err(|error| RpcError::internal(format!("tako can't keep this: {error}")))
}

pub async fn run_now(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<ScheduleStarted, RpcError> {
    let found = find(&daemon, params.as_ref()).await?;
    let run = run::start(&daemon, &found, RunCause::You).await?;
    Ok(ScheduleStarted { run })
}

pub fn stop(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let schedule: ScheduleId = field(params, "schedule")?;
    let _until_it_ends = run::ask_to_stop(daemon, &schedule);
    Ok(Empty {})
}

pub async fn set_on(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let on: bool = field(params.as_ref(), "on")?;
    let found = find(&daemon, params.as_ref()).await?;
    if on {
        run::check_trust(&daemon, &found).await?;
    }
    let changing = Arc::clone(&daemon);
    in_background(move || turn(&changing, &found, on)).await??;
    schedules::changed(&daemon);
    Ok(Empty {})
}

fn turn(daemon: &Daemon, found: &Found, on: bool) -> Result<(), RpcError> {
    match &found.id.repo {
        None => daemon
            .schedules()
            .timer()
            .set_off(&found::key_of(&found.id), !on)
            .map_err(|error| RpcError::internal(format!("tako can't keep this: {error}"))),
        Some(repo) => {
            let folder = on.then_some(found.folder.as_path());
            turn_on_in(daemon, repo, &found.id.name, folder)
        }
    }
}

fn turn_on_in(
    daemon: &Daemon,
    repo: &RepoId,
    name: &str,
    folder: Option<&Path>,
) -> Result<(), RpcError> {
    let key = switches::on_key::<definitions::schedule::Schedule>(name);
    let value = folder.map_or(Value::Null, |folder| Value::from(folder.to_string_lossy()));
    repo_settings::write(&daemon.config().home, repo, &[(key.clone(), value)])
        .map_err(|error| storage::set_error(key, error))
}

pub fn read_cron(daemon: &Daemon, params: Option<&Value>) -> Result<CronRead, RpcError> {
    let line: String = field(params, "cron")?;
    let now = daemon.config().clock.now();
    let read = Cron::parse(&line).and_then(|cron| {
        let next = cron
            .next_after(&now)
            .ok_or_else(|| format!("{line:?} never comes."))?;
        Ok(CronRead::Runs {
            when: cron.words(),
            next: next.timestamp().to_string(),
        })
    });
    Ok(read.unwrap_or_else(|message| CronRead::Wrong { message }))
}

pub async fn add(daemon: Arc<Daemon>, params: Option<Value>) -> Result<ScheduleAdded, RpcError> {
    let params = params.as_ref();
    let new = ScheduleAddParams {
        name: field(params, "name")?,
        run: field(params, "run")?,
        cron: field(params, "cron")?,
        place: field(params, "place")?,
    };
    check(&new)?;
    let (place, folder) = match &new.place {
        SchedulePlace::You { folder } => (NewDefinitionPlace::You, folder.clone()),
        SchedulePlace::Repo { folder } => {
            let folder = folder.clone();
            (NewDefinitionPlace::Repo { folder }, None)
        }
    };
    let yaml = ScheduleYaml {
        name: new.name.clone(),
        run: new.run,
        cron: new.cron,
        folder,
    };
    let text =
        serde_saphyr::to_string(&yaml).map_err(|error| RpcError::internal(error.to_string()))?;
    let file = NewFile {
        name: new.name.clone(),
        place,
        file: FileText {
            text,
            extension: SCHEDULES.extensions[0].to_string(),
        },
    };
    definition_methods::save(&daemon, &SCHEDULES, file).await?;
    let repo = match new.place {
        SchedulePlace::You { .. } => None,
        SchedulePlace::Repo { folder } => Some(turn_on_the_new(&daemon, &new.name, folder).await?),
    };
    schedules::changed(&daemon);
    Ok(ScheduleAdded {
        schedule: ScheduleId {
            repo,
            name: new.name,
        },
    })
}

fn check(new: &ScheduleAddParams) -> Result<(), RpcError> {
    let folder = match &new.place {
        SchedulePlace::You { folder } => folder.as_deref(),
        SchedulePlace::Repo { .. } => None,
    };
    check_name(&new.name).map_err(|message| invalid("name", message))?;
    check_run(&new.run).map_err(|message| invalid("run", message))?;
    Cron::parse(&new.cron).map_err(|message| invalid("cron", message))?;
    check_folder(folder).map_err(|message| invalid("folder", message))
}

async fn turn_on_the_new(
    daemon: &Arc<Daemon>,
    name: &str,
    folder: PathBuf,
) -> Result<RepoId, RpcError> {
    let (daemon, name) = (Arc::clone(daemon), name.to_string());
    in_background(move || {
        let known = daemon.trust().known(&folder).and_then(|known| known.repo);
        let repo = known.ok_or_else(|| RpcError::bad_folder(&folder))?;
        turn_on_in(&daemon, &repo, &name, Some(&folder))?;
        Ok(repo)
    })
    .await?
}

pub async fn delete(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let found = find(&daemon, params.as_ref()).await?;
    if let Some(until_it_ends) = run::ask_to_stop(&daemon, &found.id) {
        until_it_ends.await;
    }
    let deleting = Arc::clone(&daemon);
    in_background(move || delete_file_and_runs(&deleting, &found)).await??;
    schedules::changed(&daemon);
    Ok(Empty {})
}

fn delete_file_and_runs(daemon: &Daemon, found: &Found) -> Result<(), RpcError> {
    let failed = |error: io::Error| {
        let path = found.path.display();
        RpcError::internal(format!("tako can't delete {path}: {error}"))
    };
    if let Some(repo) = &found.id.repo {
        keep_the_rest_trusted(daemon, repo, found).map_err(failed)?;
        fs::remove_file(&found.path).map_err(failed)?;
        trust_methods::check_now(daemon, &found.folder);
        turn_on_in(daemon, repo, &found.id.name, None)?;
    } else {
        fs::remove_file(&found.path).map_err(failed)?;
    }
    let schedules = daemon.schedules();
    schedules.timer().forget(&found::key_of(&found.id));
    schedules.log().delete(&found.id).map_err(failed)
}

fn keep_the_rest_trusted(daemon: &Daemon, repo: &RepoId, found: &Found) -> io::Result<()> {
    let file_name = found.path.file_name().unwrap_or_default().to_string_lossy();
    let in_the_repo = [TAKO_FOLDER, SCHEDULES.folder, &file_name].join("/");
    let before = fs::read(&found.path)?;
    let home = &daemon.config().home;
    daemon
        .trust()
        .change_records(|| record::record_own_removal(home, repo, &in_the_repo, &before))
        .map(drop)
}

async fn find(daemon: &Arc<Daemon>, params: Option<&Value>) -> Result<Found, RpcError> {
    let schedule: ScheduleId = field(params, "schedule")?;
    let found = found::one(daemon, &schedule).await;
    found.ok_or_else(|| RpcError::not_found("schedule", &schedule.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_shows_its_last_lines() {
        let text: String = (0..1000).map(|line| format!("line {line}\n")).collect();
        let shown = last_lines(&text);
        assert_eq!(shown.lines().count(), MOST_LINES);
        assert!(shown.starts_with("line 600\n"));
        assert!(shown.ends_with("line 999\n"));
        assert_eq!(last_lines("one\ntwo\n"), "one\ntwo\n");
        assert_eq!(last_lines(""), "");
    }

    #[test]
    fn a_log_with_long_lines_shows_less() {
        let text: String = (0..100)
            .map(|line| format!("line {line} {}\n", "é".repeat(4000)))
            .collect();
        let shown = last_lines(&text);
        assert!(shown.len() <= MOST_BYTES);
        assert!(shown.starts_with("line "));
        assert!(shown.lines().last().unwrap().starts_with("line 99 "));
    }
}
