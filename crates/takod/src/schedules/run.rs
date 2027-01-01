mod script;

use std::collections::hash_map::Entry;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::future::join_all;
use jiff::Timestamp;
use tako_crash::hide_home;
use tako_protocol::schedule::{
    RunCause, RunId, RunOutcome, ScheduleId, ScheduleRun, ScheduleRunParams,
};
use tako_protocol::{RpcError, code, method};
use tokio::sync::watch;

use self::script::{Ended, Script};
use super::found::Found;
use super::output::{KeptEnd, Output};
use crate::daemon::Daemon;
use crate::switches::is_trusted_as;
use crate::trust_methods;

const TELL_APPS_EVERY: Duration = Duration::from_millis(500);
const RUN_ID: &str = "%Y-%m-%dT%H-%M-%SZ";

pub struct Live {
    run: ScheduleRun,
    end: KeptEnd,
    stop: watch::Sender<bool>,
    ended: watch::Receiver<()>,
}

struct Running {
    daemon: Arc<Daemon>,
    schedule: ScheduleId,
    run: ScheduleRun,
    started: Timestamp,
    output: Output,
    stop: watch::Receiver<bool>,
    _ended: watch::Sender<()>,
}

pub async fn start_or_skip(
    daemon: &Arc<Daemon>,
    found: &Found,
    cause: RunCause,
) -> Result<(), RpcError> {
    let still_runs = live_run(daemon, &found.id).map(|run| run.started);
    let Some(still_runs) = still_runs else {
        return start(daemon, found, cause).await.map(drop);
    };
    let skipped = new_run(daemon, found, cause, RunOutcome::Skipped { still_runs });
    keep(daemon, &found.id, &skipped);
    super::tell_apps(daemon);
    Ok(())
}

pub async fn start(
    daemon: &Arc<Daemon>,
    found: &Found,
    cause: RunCause,
) -> Result<RunId, RpcError> {
    if let Err(error) = &found.read {
        return Err(RpcError::invalid_request(error.message.clone()));
    }
    check_trust(daemon, found).await?;
    daemon.refuse_new_work()?;
    let schedules = daemon.schedules();
    let mut live = schedules.live();
    let Entry::Vacant(place) = live.entry(found.id.clone()) else {
        return Err(RpcError::new(
            code::INVALID_REQUEST,
            format!("{} still runs.", found.id.name),
        ));
    };
    let run = new_run(daemon, found, cause, RunOutcome::Running);
    let file = schedules
        .log()
        .create_file(&found.id, &run.id)
        .inspect_err(|error| tracing::error!(%error, "can't make the log of a schedule"));
    let output = Output::new(file.ok(), daemon.secret_values());
    let (stop, asked_to_stop) = watch::channel(false);
    let (is_running, ended) = watch::channel(());
    place.insert(Live {
        run: run.clone(),
        end: output.end(),
        stop,
        ended,
    });
    drop(live);
    daemon.schedule_started();
    keep(daemon, &found.id, &run);
    super::tell_apps(daemon);
    let id = run.id.clone();
    let running = Running {
        daemon: Arc::clone(daemon),
        schedule: found.id.clone(),
        started: daemon.config().clock.now().timestamp(),
        run,
        output,
        stop: asked_to_stop,
        _ended: is_running,
    };
    tokio::spawn(running.until_it_ends());
    Ok(id)
}

pub async fn check_trust(daemon: &Arc<Daemon>, found: &Found) -> Result<(), RpcError> {
    let Some(repo) = found.id.repo.clone() else {
        return Ok(());
    };
    let (checking, folder) = (Arc::clone(daemon), found.folder.clone());
    tokio::task::spawn_blocking(move || {
        trust_methods::check_now(&checking, &folder);
        if is_trusted_as(&checking, &folder, &repo) {
            return Ok(());
        }
        let own = checking.trust().repo_or_folder(&folder);
        Err(RpcError::not_trusted(&folder, own))
    })
    .await
    .map_err(|error| RpcError::internal(error.to_string()))?
}

fn new_run(daemon: &Daemon, found: &Found, cause: RunCause, outcome: RunOutcome) -> ScheduleRun {
    let now = daemon.config().clock.now().timestamp();
    let first = now.strftime(RUN_ID).to_string();
    let log = daemon.schedules().log();
    let more = (2..).map(|number| format!("{first}-{number}"));
    let free = std::iter::once(first.clone())
        .chain(more)
        .map(RunId)
        .find(|id| !log.is_taken(&found.id, id));
    ScheduleRun {
        id: free.unwrap_or(RunId(first)),
        cause,
        started: now.to_string(),
        command: found
            .read
            .as_ref()
            .map(|read| read.run.clone())
            .unwrap_or_default(),
        folder: found.folder.clone(),
        outcome,
        took_ms: None,
        lost_output: false,
        seen: false,
    }
}

fn keep(daemon: &Daemon, schedule: &ScheduleId, run: &ScheduleRun) {
    if let Err(error) = daemon.schedules().log().add(schedule, run) {
        tracing::error!(%error, schedule = %schedule.name, "can't keep a run of a schedule");
    }
}

pub fn live_run(daemon: &Daemon, schedule: &ScheduleId) -> Option<ScheduleRun> {
    let live = daemon.schedules().live();
    live.get(schedule).map(|live| live.run.clone())
}

pub fn end_of_the_output(daemon: &Daemon, schedule: &ScheduleId, run: &RunId) -> Option<KeptEnd> {
    let live = daemon.schedules().live();
    let live = live.get(schedule).filter(|live| live.run.id == *run)?;
    Some(live.end.clone())
}

pub fn ask_to_stop(daemon: &Daemon, schedule: &ScheduleId) -> Option<impl Future<Output = ()>> {
    let live = daemon.schedules().live();
    let live = live.get(schedule)?;
    live.stop.send_replace(true);
    let mut ended = live.ended.clone();
    Some(async move { while ended.changed().await.is_ok() {} })
}

pub async fn stop_all(daemon: &Daemon) {
    let running: Vec<ScheduleId> = daemon.schedules().live().keys().cloned().collect();
    let stops = running
        .iter()
        .filter_map(|schedule| ask_to_stop(daemon, schedule));
    join_all(stops).await;
}

impl Running {
    async fn until_it_ends(mut self) {
        let outcome = self.run_the_script().await;
        self.output.push_line(&last_line(&outcome));
        let now = self.daemon.config().clock.now().timestamp();
        let took = now.duration_since(self.started).as_millis();
        let ended = ScheduleRun {
            outcome,
            took_ms: Some(u64::try_from(took).unwrap_or_default()),
            lost_output: self.output.finish(),
            ..self.run
        };
        keep(&self.daemon, &self.schedule, &ended);
        self.daemon.schedules().live().remove(&self.schedule);
        super::tell_apps(&self.daemon);
        self.daemon.schedule_ended();
    }

    async fn run_the_script(&mut self) -> RunOutcome {
        self.output.push_line(&format!("$ {}", self.run.command));
        if !self.run.folder.is_dir() {
            let user_home = self.daemon.config().user_home();
            let folder = self.run.folder.display().to_string();
            return RunOutcome::Failed {
                message: format!("no folder {}", hide_home(&folder, user_home.as_deref())),
            };
        }
        let path = self.daemon.agents().env().await.path;
        let script = Script {
            command: &self.run.command,
            folder: &self.run.folder,
            path: &path,
        };
        let (daemon, output) = (&self.daemon, &mut self.output);
        let news = ScheduleRunParams {
            schedule: self.schedule.clone(),
            run: self.run.id.clone(),
        };
        let mut told = Instant::now();
        let mut has_news = false;
        let heard = |bytes: Option<&[u8]>| {
            if let Some(bytes) = bytes {
                output.push(bytes);
                has_news = true;
            }
            if has_news && told.elapsed() >= TELL_APPS_EVERY {
                daemon.notify_apps(method::SCHEDULE_OUTPUT, &news);
                (told, has_news) = (Instant::now(), false);
            }
        };
        match script.run(&mut self.stop, heard).await {
            Ok(Ended::Exited(code)) => RunOutcome::Exited { code },
            Ok(Ended::Stopped) => RunOutcome::Stopped,
            Err(error) => RunOutcome::Failed {
                message: format!("tako can't start the command: {error}"),
            },
        }
    }
}

fn last_line(outcome: &RunOutcome) -> String {
    match outcome {
        RunOutcome::Exited { code } => format!("exit {code}"),
        RunOutcome::Failed { message } => message.clone(),
        RunOutcome::Running | RunOutcome::Stopped | RunOutcome::Skipped { .. } => {
            "stopped".to_string()
        }
    }
}
