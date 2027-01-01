mod change;
mod file;
mod redaction;

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use jiff::civil::Date;
use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::blank::Blank;
use tako_protocol::evidence::Evidence;
use tako_protocol::explain::{ExplainBack, ExplainState};
use tako_protocol::guess::Guess;
use tako_protocol::retro::Retro;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{
    Author, Compare, CompareId, CompareOutcome, CompareState, Found, LoopRun, Plan, PlanArm,
    PlanChange, PlanChangedReason, PlanState, Stakes, StakesWentUp, Step, StepId, StepState, Task,
    TaskId,
};
use tako_protocol::types::{SessionId, WaitsFor};

use crate::daemon::Daemon;
use crate::learning_session;
use crate::loops::record::TaskRun;
use crate::loops::shown::shown;
use crate::sessions::SESSIONS;

const ENOUGH_EVIDENCE: &str = "You added enough evidence. End your turn with your handoff.";

pub(crate) use redaction::redact_task;

#[derive(Debug, Default)]
pub(crate) struct Tasks {
    folder: PathBuf,
    newest: BTreeMap<SessionId, Newest>,
}

#[derive(Debug, Default)]
struct Newest {
    number: u32,
    task: Option<Task>,
}

impl Tasks {
    pub(crate) fn new(home: &Path) -> Tasks {
        Tasks {
            folder: home.join(SESSIONS),
            newest: BTreeMap::new(),
        }
    }

    pub(crate) fn load(&mut self, sessions: &[SessionId]) {
        self.newest = sessions
            .iter()
            .filter_map(|session| {
                let number = file::newest_number(&self.folder, session)?;
                let mut task = file::read(&self.folder, session, number);
                if let Some(plan) = task.as_mut().and_then(|task| task.plan.as_mut())
                    && change::stop_writing(plan)
                    && let Some(task) = &task
                {
                    file::write(&self.folder, task, number);
                }
                Some((session.clone(), Newest { number, task }))
            })
            .collect();
    }

    pub(crate) fn get(&self, session: &SessionId) -> Option<&Task> {
        self.newest.get(session)?.task.as_ref()
    }

    fn written_by(&self, arm: &ArmId) -> Option<(SessionId, TaskId)> {
        self.newest.iter().find_map(|(session, newest)| {
            let task = newest.task.as_ref()?;
            is_written_by(task.plan.as_ref()?, arm).then(|| (session.clone(), task.task.clone()))
        })
    }

    pub(crate) fn waits(&self) -> impl Iterator<Item = (&SessionId, WaitsFor)> {
        self.newest
            .iter()
            .filter_map(|(session, newest)| Some((session, waits_for(newest.task.as_ref()?)?)))
    }

    pub(crate) fn remove(&mut self, session: &SessionId) -> io::Result<()> {
        file::remove_folder(&self.folder, session)?;
        self.newest.remove(session);
        Ok(())
    }

    fn add(&mut self, session: &SessionId, prompt: &str, known_values: &[String]) -> TaskId {
        let newest = self.newest.entry(session.clone()).or_default();
        if let Some(last) = newest.task.as_mut()
            && close_every_compare(last)
        {
            file::write(&self.folder, last, newest.number);
        }
        let explain = newest.task.as_ref().and_then(still_to_explain);
        let had_a_retro = newest.task.as_ref().and_then(|last| last.retro);
        newest.number += 1;
        let mut task = Task {
            task: file::task_id(newest.number),
            session: session.clone(),
            prompt: prompt.to_string(),
            plan: None,
            guess: None,
            evidence: Vec::new(),
            compares: Vec::new(),
            explain,
            retro: had_a_retro.map(|_| Retro::Over),
            blank: None,
            learning: None,
            run: None,
        };
        redact_task(&mut task, known_values);
        file::write(&self.folder, &task, newest.number);
        let id = task.task.clone();
        newest.task = Some(task);
        id
    }

    pub(crate) fn show(&mut self, run: &TaskRun, known_values: &[String]) -> Result<(), RpcError> {
        self.change(&run.session, &run.task, known_values, |task| {
            let run = run.redacted(known_values);
            let newer = Some(shown(&run, task.plan.as_ref()));
            let learning = learning_session::shown(&run);
            if task.run == newer && task.learning == learning {
                return Err(RpcError::plan_changed(PlanChangedReason::State));
            }
            task.run = newer;
            task.learning = learning;
            Ok(())
        })
    }

    fn change<T>(
        &mut self,
        session: &SessionId,
        task: &TaskId,
        known_values: &[String],
        change: impl FnOnce(&mut Task) -> Result<T, RpcError>,
    ) -> Result<T, RpcError> {
        let not_found = || RpcError::not_found("task", &task.0);
        let newest = self.newest.get_mut(session).ok_or_else(not_found)?;
        let current = newest
            .task
            .as_mut()
            .filter(|current| current.task == *task)
            .ok_or_else(not_found)?;
        let mut changed = current.clone();
        let result = change(&mut changed)?;
        redact_task(&mut changed, known_values);
        file::write(&self.folder, &changed, newest.number);
        *current = changed;
        Ok(result)
    }
}

pub fn add_task(daemon: &Daemon, session: &SessionId, prompt: &str) -> Result<TaskId, RpcError> {
    daemon.change_tasks(session, |tasks, known_values| {
        Ok(tasks.add(session, prompt, known_values))
    })
}

pub(crate) fn next_number(daemon: &Daemon, session: &SessionId) -> u32 {
    daemon.with_tasks(|tasks| tasks.newest.get(session).map_or(0, |newest| newest.number)) + 1
}

pub(crate) fn show_run(daemon: &Daemon, session: &SessionId) {
    let shown = daemon.change_tasks(session, |tasks, known_values| {
        let run = daemon.runs().get(session);
        let run = run.ok_or_else(|| RpcError::not_found("run", &session.0))?;
        tasks.show(&run, known_values)
    });
    shown.ok();
}

pub(crate) fn plan_is_written(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    was_to_have_steps: bool,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        let plan = change::plan_of(task)?;
        if plan.state == PlanState::Writing {
            let has_none = was_to_have_steps && plan.steps.is_empty();
            plan.state = if has_none {
                PlanState::Stopped
            } else {
                PlanState::Waiting
            };
            plan.revision += 1;
        }
        Ok(())
    })
}

pub(crate) fn write_the_plan_again(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        change::write_again(change::plan_of(task)?)
    })
}

pub(crate) fn stop_the_plan(daemon: &Daemon, session: &SessionId, task: &TaskId) {
    change_task(daemon, session, task, |task| {
        let has_stopped = change::stop_writing(change::plan_of(task)?);
        has_stopped
            .then_some(())
            .ok_or_else(|| RpcError::plan_changed(PlanChangedReason::State))
    })
    .ok();
}

pub(crate) fn forget_the_steps(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        change::plan_of(task)?.steps.clear();
        Ok(())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TakesSteps {
    UntilYouPressGo,
    Always,
}

pub(crate) fn add_step(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    takes: TakesSteps,
    by: Author,
    step: Step,
) -> Result<StepId, RpcError> {
    change_task(daemon, session, task, |task| {
        let plan = change::plan_of(task)?;
        plan.state = match (plan.state, takes) {
            (PlanState::Writing | PlanState::Stopped, _) => PlanState::Writing,
            (PlanState::Approved, TakesSteps::Always) => PlanState::Approved,
            _ => return Err(RpcError::plan_changed(PlanChangedReason::State)),
        };
        let id = change::free_id(&plan.steps);
        plan.by = Some(by);
        plan.steps.push(Step {
            step: id.clone(),
            ..step
        });
        plan.revision += 1;
        Ok(id)
    })
}

pub fn set_plan(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    plan: Plan,
) -> Result<u32, RpcError> {
    change_task(daemon, session, task, |task| {
        let last_revision = task.plan.as_ref().map_or(0, |plan| plan.revision);
        if plan.revision != last_revision {
            return Err(RpcError::plan_changed(PlanChangedReason::Revision));
        }
        let revision = last_revision + 1;
        task.plan = Some(Plan { revision, ..plan });
        Ok(revision)
    })
}

pub(crate) fn set_plan_arms(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    arms: Vec<PlanArm>,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        change::plan_of(task)?.arms = arms;
        Ok(())
    })
}

pub(crate) fn stakes_went_up(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    why: StakesWentUp,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        let plan = change::plan_of(task)?;
        plan.found.stakes = Stakes::High;
        plan.stakes_went_up = Some(why);
        Ok(())
    })
}

pub(crate) fn set_found(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    found: Found,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        change::plan_of(task)?.found = found;
        Ok(())
    })
}

pub(crate) fn arm_ended(daemon: &Daemon, arm: &ArmId) {
    let Some((session, task)) = daemon.with_tasks(|tasks| tasks.written_by(arm)) else {
        return;
    };
    change_task(daemon, &session, &task, |task| {
        let plan = change::plan_of(task)?;
        if !is_written_by(plan, arm) || !change::stop_writing(plan) {
            return Err(RpcError::plan_changed(PlanChangedReason::State));
        }
        Ok(())
    })
    .ok();
}

fn is_written_by(plan: &Plan, arm: &ArmId) -> bool {
    plan.state == PlanState::Writing && plan.by.as_ref().is_some_and(|by| by.arm == *arm)
}

pub fn set_step(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    step: &StepId,
    state: StepState,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        let steps = task.plan.as_mut().map(|plan| &mut plan.steps);
        let changed = steps
            .into_iter()
            .flatten()
            .find(|listed| listed.step == *step)
            .ok_or_else(|| RpcError::not_found("step", &step.0))?;
        changed.state = state;
        Ok(())
    })
}

pub(crate) fn ask_for_a_guess(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    guess: Guess,
) -> bool {
    change_task(daemon, session, task, |task| {
        let is_the_first = task.guess.is_none();
        task.guess.get_or_insert(guess);
        is_the_first
            .then_some(())
            .ok_or_else(|| RpcError::invalid_request("This task has a question."))
    })
    .is_ok()
}

pub(crate) fn change_guess(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    change: impl FnOnce(&mut Guess) -> Result<(), RpcError>,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        let guess = task.guess.as_mut();
        change(guess.ok_or_else(|| RpcError::not_found("guess", &task.task.0))?)
    })
}

pub(crate) fn change_explain<T>(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    change: impl FnOnce(&mut Option<ExplainBack>) -> Result<T, RpcError>,
) -> Result<T, RpcError> {
    change_task(daemon, session, task, |task| change(&mut task.explain))
}

pub(crate) fn change_blank<T>(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    change: impl FnOnce(&mut Option<Blank>) -> Result<T, RpcError>,
) -> Result<T, RpcError> {
    change_task(daemon, session, task, |task| change(&mut task.blank))
}

pub(crate) fn change_retro(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    change: impl FnOnce(&mut Option<Retro>) -> Result<(), RpcError>,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| change(&mut task.retro))
}

pub(crate) fn put_step_first(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    step: Step,
) -> Result<StepId, RpcError> {
    change_task(daemon, session, task, |task| {
        let plan = change::plan_of(task)?;
        let id = change::free_id(&plan.steps);
        let step = Step {
            step: id.clone(),
            ..step
        };
        plan.steps.insert(0, step);
        plan.revision += 1;
        Ok(id)
    })
}

pub(crate) fn add_evidence(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    evidence: Evidence,
    most_of_an_arm: usize,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        let of_the_arm = |one: &&Evidence| one.by.arm == evidence.by.arm;
        if task.evidence.iter().filter(of_the_arm).count() >= most_of_an_arm {
            return Err(RpcError::invalid_request(ENOUGH_EVIDENCE));
        }
        task.evidence.push(evidence);
        Ok(())
    })
}

pub fn add_compare(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    compare: Compare,
) -> Result<CompareId, RpcError> {
    change_task(daemon, session, task, |task| {
        let id = CompareId(format!("c{}", task.compares.len() + 1));
        task.compares.push(Compare {
            compare: id.clone(),
            ..compare
        });
        Ok(id)
    })
}

pub fn saved_for_practice(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    due: Date,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        if let Some(newest) = task.compares.last_mut() {
            let due = due.to_string();
            let earlier = newest.practice_due.take().filter(|own| *own <= due);
            newest.practice_due = Some(earlier.unwrap_or(due));
        }
        Ok(())
    })
}

pub(crate) fn change_plan(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    asked: PlanChange,
) -> Result<(), RpcError> {
    let repos: Vec<RepoId> = daemon
        .session_file(session)?
        .repos
        .into_iter()
        .map(|entry| entry.repo)
        .collect();
    change_task(daemon, session, task, |task| {
        change::apply(change::plan_of(task)?, asked, &repos)
    })
}

pub(crate) fn approve_plan(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    revision: u32,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        change::approve(change::plan_of(task)?, revision)
    })
}

pub(crate) fn close_compare(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    compare: &CompareId,
    then_asks: Option<Retro>,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        let closed = task
            .compares
            .iter_mut()
            .find(|listed| listed.compare == *compare)
            .ok_or_else(|| RpcError::not_found("compare", &compare.0))?;
        closed.state = CompareState::Closed;
        task.retro = task.retro.or(then_asks);
        Ok(())
    })
}

fn change_task<T>(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    change: impl FnOnce(&mut Task) -> Result<T, RpcError>,
) -> Result<T, RpcError> {
    daemon.change_tasks(session, |tasks, known_values| {
        tasks.change(session, task, known_values, change)
    })
}

fn waits_for(task: &Task) -> Option<WaitsFor> {
    let plan_waits = task
        .plan
        .as_ref()
        .is_some_and(|plan| matches!(plan.state, PlanState::Waiting | PlanState::Stopped));
    if task.open_guess().is_some() {
        Some(WaitsFor::Guess)
    } else if plan_waits {
        Some(WaitsFor::Plan)
    } else if task.run.as_ref().is_some_and(LoopRun::waits_for_you) {
        Some(WaitsFor::Loop)
    } else if task.compares.iter().any(needs_reading) {
        Some(WaitsFor::Compare)
    } else {
        None
    }
}

fn needs_reading(compare: &Compare) -> bool {
    compare.is_open() && compare.outcome() != CompareOutcome::Right
}

fn still_to_explain(last: &Task) -> Option<ExplainBack> {
    let mut explain = last.explain_to_wait_for()?.clone();
    if !has_no_try_left(&explain.state) {
        explain.state = ExplainState::Ready;
    }
    Some(explain)
}

fn has_no_try_left(state: &ExplainState) -> bool {
    matches!(
        state,
        ExplainState::OneGap {
            can_try_again: false,
            ..
        }
    )
}

fn close_every_compare(task: &mut Task) -> bool {
    let had_open = task.compares.iter().any(Compare::is_open);
    for compare in &mut task.compares {
        compare.state = CompareState::Closed;
    }
    had_open
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde::de::DeserializeOwned;
    use tako_protocol::task::{PlanChangedData, TaskChanged};
    use tako_protocol::types::{ClientKind, SessionState, SessionStateChanged};
    use tako_protocol::{Message, Notification, code, method};
    use tako_redact::REDACTED;
    use tako_testkit::{sample, sample_task};
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    use super::*;
    use crate::config::Config;

    struct Fixture {
        home: tempfile::TempDir,
        daemon: Daemon,
        app: UnboundedReceiver<Vec<u8>>,
    }

    fn retry() -> SessionId {
        SessionId("retry".to_string())
    }

    fn sample_plan() -> Plan {
        Plan {
            revision: 0,
            ..sample_task("plan-waiting").plan.unwrap()
        }
    }

    fn splitter() -> ArmId {
        sample_plan().by.unwrap().arm
    }

    fn daemon_in(home: &Path) -> (Daemon, UnboundedReceiver<Vec<u8>>) {
        let daemon = Daemon::new(Config::new(home.to_path_buf()));
        daemon.load_sessions();
        let (outbox, app) = unbounded_channel();
        daemon.register(1, ClientKind::App, true, outbox);
        (daemon, app)
    }

    fn fixture() -> Fixture {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(SESSIONS)).unwrap();
        fs::write(
            home.path().join("sessions/retry.yaml"),
            "session: retry\nmode: ask\nfolders: [/repos/sync-service]\n",
        )
        .unwrap();
        let (daemon, app) = daemon_in(home.path());
        Fixture { home, daemon, app }
    }

    impl Fixture {
        fn next(&mut self) -> Option<Notification> {
            match Message::parse(&self.app.try_recv().ok()?).unwrap() {
                Message::Notification(notification) => Some(notification),
                other => panic!("not a notification: {other:?}"),
            }
        }

        fn next_as<T: DeserializeOwned>(&mut self, method: &str) -> T {
            let notification = self.next().expect("no notification");
            assert_eq!(notification.method, method);
            serde_json::from_value(notification.params.unwrap()).unwrap()
        }

        fn forget_notifications(&mut self) {
            while self.next().is_some() {}
        }

        fn task(&self) -> Task {
            self.daemon.task(&retry()).expect("no task")
        }

        fn file(&self, number: u32) -> String {
            let path = format!("sessions/retry/task-{number}.yaml");
            fs::read_to_string(self.home.path().join(path)).unwrap()
        }

        fn state(&self) -> (SessionState, Option<WaitsFor>) {
            let listed = self.daemon.list_sessions().sessions;
            (listed[0].state, listed[0].waits_for)
        }

        fn add(&self, prompt: &str) -> TaskId {
            add_task(&self.daemon, &retry(), prompt).unwrap()
        }

        fn add_with_plan(&self) -> TaskId {
            let task = self.add("Add retry.");
            set_plan(&self.daemon, &retry(), &task, sample_plan()).unwrap();
            task
        }

        fn add_with_steps_so_far(&self) -> (TaskId, Plan) {
            let task = self.add("Add retry.");
            let writing = Plan {
                state: PlanState::Writing,
                ..sample_plan()
            };
            let revision = set_plan(&self.daemon, &retry(), &task, writing.clone()).unwrap();
            let next = Plan {
                revision,
                ..writing
            };
            (task, next)
        }

        fn plan(&self) -> Plan {
            self.task().plan.expect("no plan")
        }

        fn change_plan(&self, task: &TaskId, change: PlanChange) {
            change_plan(&self.daemon, &retry(), task, change).unwrap();
        }

        fn is_refused(&self, task: &TaskId, late: Plan) -> bool {
            let before = self.plan();
            let error = set_plan(&self.daemon, &retry(), task, late).unwrap_err();
            let data: PlanChangedData = error.data_as().unwrap();
            data.reason == PlanChangedReason::Revision && self.plan() == before
        }

        fn add_compare(&self, task: &TaskId) -> CompareId {
            let compare = sample_task("compare-open").compares.remove(0);
            add_compare(&self.daemon, &retry(), task, compare).unwrap()
        }
    }

    #[test]
    fn a_new_task_has_no_plan_and_goes_to_the_app() {
        let mut fixture = fixture();
        let id = fixture.add("Add retry.");
        assert_eq!(id.0, "task-1");
        let changed: TaskChanged = fixture.next_as(method::TASK_CHANGED);
        assert_eq!(changed.task, fixture.task());
        assert_eq!(changed.task.plan, None);
        assert!(fixture.file(1).contains("prompt: Add retry."));
        assert_eq!(fixture.next(), None);
        assert_eq!(fixture.state(), (SessionState::Done, None));
    }

    #[test]
    fn a_plan_that_waits_needs_you_after_the_task_changed() {
        let mut fixture = fixture();
        fixture.add("Add retry.");
        fixture.forget_notifications();
        let task = fixture.task().task;
        set_plan(&fixture.daemon, &retry(), &task, sample_plan()).unwrap();
        let changed: TaskChanged = fixture.next_as(method::TASK_CHANGED);
        assert_eq!(changed.task.plan.unwrap().revision, 1);
        let state: SessionStateChanged = fixture.next_as(method::SESSION_STATE);
        assert_eq!(state.state, SessionState::NeedsYou);
        assert_eq!(state.waits_for, Some(WaitsFor::Plan));
        let next = Plan {
            revision: 1,
            ..sample_plan()
        };
        assert_eq!(set_plan(&fixture.daemon, &retry(), &task, next).unwrap(), 2);
        assert_eq!(fixture.plan().revision, 2);
    }

    #[test]
    fn a_plan_stops_when_its_arm_ends() {
        let mut fixture = fixture();
        let (_, _) = fixture.add_with_steps_so_far();
        fixture.forget_notifications();
        arm_ended(&fixture.daemon, &ArmId("reader-1".to_string()));
        assert_eq!(fixture.next(), None);
        arm_ended(&fixture.daemon, &splitter());
        let changed: TaskChanged = fixture.next_as(method::TASK_CHANGED);
        let plan = changed.task.plan.unwrap();
        assert_eq!(plan.state, PlanState::Stopped);
        assert_eq!(plan.steps, sample_plan().steps);
        let state: SessionStateChanged = fixture.next_as(method::SESSION_STATE);
        assert_eq!(
            (state.state, state.waits_for),
            (SessionState::NeedsYou, Some(WaitsFor::Plan))
        );
        fixture.forget_notifications();
        arm_ended(&fixture.daemon, &splitter());
        assert_eq!(fixture.next(), None);
    }

    #[test]
    fn a_plan_that_waits_stays_when_its_arm_ends() {
        let fixture = fixture();
        fixture.add_with_plan();
        let before = fixture.plan();
        arm_ended(&fixture.daemon, &splitter());
        assert_eq!(fixture.plan(), before);
    }

    #[test]
    fn a_plan_that_was_being_written_is_stopped_after_a_restart() {
        let first = fixture();
        let (task, late) = first.add_with_steps_so_far();
        let (daemon, app) = daemon_in(first.home.path());
        let restarted = Fixture {
            home: first.home,
            daemon,
            app,
        };
        assert_eq!(restarted.plan().state, PlanState::Stopped);
        assert_eq!(restarted.plan().steps, sample_plan().steps);
        assert!(restarted.file(1).contains("state: stopped"));
        assert!(restarted.is_refused(&task, late));
        restarted.change_plan(&task, PlanChange::UseSteps);
        assert_eq!(restarted.plan().state, PlanState::Waiting);
    }

    #[test]
    fn a_late_step_never_reaches_the_steps_you_use() {
        let fixture = fixture();
        let (task, late) = fixture.add_with_steps_so_far();
        arm_ended(&fixture.daemon, &splitter());
        assert!(fixture.is_refused(&task, late.clone()));
        fixture.change_plan(&task, PlanChange::UseSteps);
        assert!(fixture.is_refused(&task, late));
    }

    #[test]
    fn a_late_step_never_reaches_the_step_you_add() {
        let fixture = fixture();
        let (task, late) = fixture.add_with_steps_so_far();
        arm_ended(&fixture.daemon, &splitter());
        let first = PlanChange::Add {
            text: "Log each retry".to_string(),
            repo: None,
            after: None,
        };
        fixture.change_plan(&task, first);
        assert_eq!(fixture.plan().state, PlanState::Waiting);
        assert!(fixture.is_refused(&task, late));
    }

    #[test]
    fn the_old_steps_stay_until_a_new_arm_writes_one() {
        let fixture = fixture();
        let (task, late) = fixture.add_with_steps_so_far();
        arm_ended(&fixture.daemon, &splitter());
        let mut by_a_new_arm = Plan {
            revision: fixture.plan().revision,
            ..late.clone()
        };
        by_a_new_arm.by.as_mut().unwrap().arm = ArmId("splitter-2".to_string());
        by_a_new_arm.steps.truncate(1);
        set_plan(&fixture.daemon, &retry(), &task, by_a_new_arm).unwrap();
        assert_eq!(fixture.plan().steps.len(), 1);
        assert!(fixture.is_refused(&task, late));
        arm_ended(&fixture.daemon, &splitter());
        assert_eq!(fixture.plan().state, PlanState::Writing);
    }

    #[test]
    fn a_step_that_moves_on_keeps_the_revision() {
        let fixture = fixture();
        let task = fixture.add_with_plan();
        let step = StepId("s1".to_string());
        set_step(&fixture.daemon, &retry(), &task, &step, StepState::Running).unwrap();
        let plan = fixture.task().plan.unwrap();
        assert_eq!(plan.steps[0].state, StepState::Running);
        approve_plan(&fixture.daemon, &retry(), &task, plan.revision).unwrap();
        assert_eq!(fixture.state(), (SessionState::Done, None));
    }

    #[test]
    fn got_it_ends_the_wait_for_a_compare() {
        let mut fixture = fixture();
        let task = fixture.add("Add retry.");
        assert_eq!(fixture.add_compare(&task).0, "c1");
        let second = fixture.add_compare(&task);
        assert_eq!(second.0, "c2");
        close_compare(&fixture.daemon, &retry(), &task, &second, None).unwrap();
        assert_eq!(
            fixture.state(),
            (SessionState::NeedsYou, Some(WaitsFor::Compare))
        );
        fixture.forget_notifications();
        close_compare(
            &fixture.daemon,
            &retry(),
            &task,
            &CompareId("c1".to_string()),
            None,
        )
        .unwrap();
        let _: TaskChanged = fixture.next_as(method::TASK_CHANGED);
        let state: SessionStateChanged = fixture.next_as(method::SESSION_STATE);
        assert_eq!((state.state, state.waits_for), (SessionState::Done, None));
    }

    #[test]
    fn an_open_compare_you_guessed_right_doesnt_need_you() {
        let fixture = fixture();
        let task = fixture.add("Add retry.");
        let mut right = sample_task("compare-open").compares.remove(0);
        right.result.retain(|part| !part.surprise);
        assert_eq!(right.outcome(), CompareOutcome::Right);
        add_compare(&fixture.daemon, &retry(), &task, right).unwrap();
        assert!(fixture.task().compares[0].is_open());
        assert_eq!(fixture.state(), (SessionState::Done, None));
        fixture.add_compare(&task);
        assert_eq!(
            fixture.state(),
            (SessionState::NeedsYou, Some(WaitsFor::Compare))
        );
    }

    #[test]
    fn a_new_task_closes_the_compares_of_the_last_one() {
        let fixture = fixture();
        let first = fixture.add("Add retry.");
        fixture.add_compare(&first);
        assert!(fixture.file(1).contains("state: open"));
        let second = fixture.add("Add a test.");
        assert_eq!(second.0, "task-2");
        assert!(fixture.file(1).contains("state: closed"));
        assert_eq!(fixture.state(), (SessionState::Done, None));
        let step = StepId("s1".to_string());
        let old = set_step(&fixture.daemon, &retry(), &first, &step, StepState::Done);
        assert_eq!(old.unwrap_err().code, code::NOT_FOUND);
    }

    #[test]
    fn no_secret_reaches_the_file_or_the_app() {
        let mut fixture = fixture();
        let token = sample::github_token();
        fixture.add(&format!("Use {token}."));
        let changed: TaskChanged = fixture.next_as(method::TASK_CHANGED);
        assert_eq!(changed.task.prompt, format!("Use {REDACTED}."));
        assert!(!fixture.file(1).contains(&token));
    }

    #[test]
    fn a_refused_change_changes_nothing() {
        let mut fixture = fixture();
        let task = fixture.add_with_plan();
        fixture.forget_notifications();
        let before = fixture.file(1);
        let refused = approve_plan(&fixture.daemon, &retry(), &task, 9).unwrap_err();
        assert_eq!(refused.code, code::PLAN_CHANGED);
        assert!(refused.data_as::<PlanChangedData>().is_some());
        assert_eq!(fixture.file(1), before);
        assert_eq!(fixture.next(), None);
    }

    #[test]
    fn a_task_with_no_plan_cant_start() {
        let fixture = fixture();
        let task = fixture.add("Add retry.");
        let error = approve_plan(&fixture.daemon, &retry(), &task, 1).unwrap_err();
        assert_eq!(error.code, code::PLAN_CHANGED);
    }

    #[test]
    fn a_session_nobody_knows_gets_no_task() {
        let fixture = fixture();
        let web = SessionId("web".to_string());
        let error = add_task(&fixture.daemon, &web, "Hi").unwrap_err();
        assert_eq!(error.code, code::NOT_FOUND);
        assert!(!fixture.home.path().join("sessions/web").exists());
    }

    #[test]
    fn a_change_holds_in_memory_when_the_file_cant_be_written() {
        let fixture = fixture();
        fs::write(fixture.home.path().join("sessions/retry"), "in the way").unwrap();
        fixture.add("Add retry.");
        assert_eq!(fixture.task().prompt, "Add retry.");
    }

    #[test]
    fn a_broken_newest_file_shows_no_task_and_keeps_its_number() {
        let first = fixture();
        first.add("Add retry.");
        let broken = first.home.path().join("sessions/retry/task-2.yaml");
        fs::write(&broken, "task: [").unwrap();
        let (daemon, _app) = daemon_in(first.home.path());
        assert_eq!(daemon.task(&retry()), None);
        assert_eq!(add_task(&daemon, &retry(), "Next.").unwrap().0, "task-3");
        assert_eq!(fs::read_to_string(broken).unwrap(), "task: [");
    }
}
