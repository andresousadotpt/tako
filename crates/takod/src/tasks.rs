mod change;
mod file;
mod redaction;

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use tako_protocol::RpcError;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{
    Compare, CompareId, CompareOutcome, CompareState, Plan, PlanChange, PlanState, StepId,
    StepState, Task, TaskId,
};
use tako_protocol::types::{SessionId, WaitsFor};

use crate::daemon::Daemon;
use crate::sessions::SESSIONS;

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
                let task = file::read(&self.folder, session, number);
                Some((session.clone(), Newest { number, task }))
            })
            .collect();
    }

    pub(crate) fn get(&self, session: &SessionId) -> Option<&Task> {
        self.newest.get(session)?.task.as_ref()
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
        newest.number += 1;
        let mut task = Task {
            task: file::task_id(newest.number),
            session: session.clone(),
            prompt: prompt.to_string(),
            plan: None,
            compares: Vec::new(),
        };
        redact_task(&mut task, known_values);
        file::write(&self.folder, &task, newest.number);
        let id = task.task.clone();
        newest.task = Some(task);
        id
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

pub fn set_plan(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    plan: Plan,
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        let last_revision = task.plan.as_ref().map_or(0, |plan| plan.revision);
        task.plan = Some(Plan {
            revision: last_revision + 1,
            ..plan
        });
        Ok(())
    })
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
) -> Result<(), RpcError> {
    change_task(daemon, session, task, |task| {
        let closed = task
            .compares
            .iter_mut()
            .find(|listed| listed.compare == *compare)
            .ok_or_else(|| RpcError::not_found("compare", &compare.0))?;
        closed.state = CompareState::Closed;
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
        .is_some_and(|plan| plan.state == PlanState::Waiting);
    if plan_waits {
        Some(WaitsFor::Plan)
    } else if task.compares.iter().any(needs_reading) {
        Some(WaitsFor::Compare)
    } else {
        None
    }
}

fn needs_reading(compare: &Compare) -> bool {
    compare.is_open() && compare.outcome() != CompareOutcome::Right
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
            let plan = sample_task("plan-waiting").plan.unwrap();
            set_plan(&self.daemon, &retry(), &task, plan).unwrap();
            task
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
        let plan = sample_task("plan-waiting").plan.unwrap();
        set_plan(&fixture.daemon, &retry(), &task, plan.clone()).unwrap();
        let changed: TaskChanged = fixture.next_as(method::TASK_CHANGED);
        assert_eq!(changed.task.plan.unwrap().revision, 1);
        let state: SessionStateChanged = fixture.next_as(method::SESSION_STATE);
        assert_eq!(state.state, SessionState::NeedsYou);
        assert_eq!(state.waits_for, Some(WaitsFor::Plan));
        set_plan(&fixture.daemon, &retry(), &task, plan).unwrap();
        assert_eq!(fixture.task().plan.unwrap().revision, 2);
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
        close_compare(&fixture.daemon, &retry(), &task, &second).unwrap();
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
