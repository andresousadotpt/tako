use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_integration::arms::{params, rpc_error};
use tako_integration::{TestTakod, next_notification_named};
use tako_platform::secrets::SecretStore;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{
    CompareId, CompareOutcome, CompareState, Plan, PlanChange, PlanChangedData, PlanChangedReason,
    PlanState, StepChange, StepId, StepState, Task, TaskChanged, TaskId,
};
use tako_protocol::types::{
    ClientKind, InvalidParamsData, NotFoundData, SessionId, SessionState, SessionStateChanged,
    WaitsFor,
};
use tako_protocol::{Client, RpcError, code, method};
use tako_redact::REDACTED;
use tako_testkit::{MemorySecretStore, TempHome, sample, sample_task, sample_task_path};

const SESSION_FILE: &str = "session: retry
mode: accept_edits
folders: [/repos/sync-service, /repos/web]
repos:
    - { repo: github.com/example/sync-service, folder: /repos/sync-service }
    - { repo: github.com/example/web, folder: /repos/web }
";

struct Loaded {
    home: Arc<TempHome>,
    store: Arc<MemorySecretStore>,
    app: Client,
    takod: TestTakod,
}

fn session() -> SessionId {
    SessionId("retry".to_string())
}

fn task() -> TaskId {
    TaskId("task-1".to_string())
}

fn step(step: &str) -> StepId {
    StepId(step.to_string())
}

fn sync_service() -> RepoId {
    RepoId("github.com/example/sync-service".to_string())
}

fn task_file(home: &Path) -> PathBuf {
    home.join("sessions/retry/task-1.yaml")
}

fn start(home: Arc<TempHome>, store: Arc<MemorySecretStore>) -> Loaded {
    let secrets = Arc::clone(&store);
    let takod = TestTakod::start_shared(Arc::clone(&home), |config| {
        config.shipped_agents = Vec::new();
        config.secrets = secrets;
    });
    let app = takod.connect_as(ClientKind::App);
    Loaded {
        home,
        store,
        app,
        takod,
    }
}

fn load_text(text: &str) -> Loaded {
    let home = Arc::new(TempHome::new());
    fs::create_dir_all(home.path().join("sessions/retry")).unwrap();
    fs::write(home.path().join("sessions/retry.yaml"), SESSION_FILE).unwrap();
    fs::write(task_file(home.path()), text).unwrap();
    start(home, Arc::new(MemorySecretStore::new()))
}

fn load(sample: &str) -> Loaded {
    load_text(&fs::read_to_string(sample_task_path(sample)).unwrap())
}

impl Loaded {
    fn restart(self) -> Loaded {
        let Loaded {
            home,
            store,
            app,
            takod,
        } = self;
        drop(app);
        drop(takod);
        start(home, store)
    }

    fn task(&self) -> Option<Task> {
        self.app.get_session(&session()).unwrap().task
    }

    fn plan(&self) -> Plan {
        self.task().unwrap().plan.unwrap()
    }

    fn listed(&self) -> (SessionState, Option<WaitsFor>) {
        let listed = self.app.list_sessions().unwrap().sessions;
        assert_eq!(listed.len(), 1);
        (listed[0].state, listed[0].waits_for)
    }

    fn change(&self, change: PlanChange) {
        self.app.change_plan(&session(), &task(), &change).unwrap();
    }

    fn next_task(&self) -> Task {
        let changed = next_notification_named(&self.app, method::TASK_CHANGED);
        params::<TaskChanged>(&changed).task
    }

    fn next_state(&self) -> (SessionState, Option<WaitsFor>) {
        let changed = next_notification_named(&self.app, method::SESSION_STATE);
        let changed: SessionStateChanged = params(&changed);
        assert_eq!(changed.session, session());
        (changed.state, changed.waits_for)
    }
}

fn reason(error: &RpcError) -> PlanChangedReason {
    assert_eq!(error.code, code::PLAN_CHANGED);
    error.data_as::<PlanChangedData>().unwrap().reason
}

#[test]
fn takod_loads_each_sample_with_what_it_waits_for() {
    for (sample, listed) in [
        (
            "plan-waiting",
            (SessionState::NeedsYou, Some(WaitsFor::Plan)),
        ),
        ("plan-running", (SessionState::Done, None)),
        (
            "compare-open",
            (SessionState::NeedsYou, Some(WaitsFor::Compare)),
        ),
    ] {
        let loaded = load(sample);
        assert_eq!(loaded.task(), Some(sample_task(sample)), "{sample}");
        assert_eq!(loaded.listed(), listed, "{sample}");
    }
}

#[test]
fn the_sample_compare_is_close_with_one_surprise() {
    let compare = load("compare-open").task().unwrap().compares.remove(0);
    assert_eq!(compare.outcome(), CompareOutcome::Close);
    assert_eq!(compare.surprises(), 1);
}

#[test]
fn a_change_to_the_plan_survives_a_restart() {
    let loaded = load("plan-waiting");
    let before = loaded.plan().revision;
    loaded.change(PlanChange::Move {
        step: step("s2"),
        after: Some(step("s1")),
    });
    let sent = loaded.next_task();
    loaded.change(PlanChange::Add {
        text: "Log each retry".to_string(),
        repo: Some(sync_service()),
        after: None,
    });
    let last = loaded.next_task();
    assert_eq!(sent.plan.unwrap().revision, before + 1);
    let loaded = loaded.restart();
    assert_eq!(loaded.task(), Some(last));
    let plan = loaded.plan();
    assert_eq!(plan.revision, before + 2);
    let order: Vec<&str> = plan.steps.iter().map(|step| step.step.0.as_str()).collect();
    assert_eq!(order, ["s5", "s1", "s2", "s3", "s4"]);
    assert_eq!(plan.steps[2].changed, Some(StepChange::MovedUp));
}

#[test]
fn go_approves_the_plan_you_saw_and_no_other() {
    let loaded = load("plan-waiting");
    let seen = loaded.plan().revision;
    loaded.change(PlanChange::Skip { step: step("s4") });
    let old = rpc_error(loaded.app.start_task(&session(), &task(), seen));
    assert_eq!(reason(&old), PlanChangedReason::Revision);
    loaded
        .app
        .start_task(&session(), &task(), seen + 1)
        .unwrap();
    assert_eq!(loaded.next_state(), (SessionState::Done, None));
    assert_eq!(loaded.listed(), (SessionState::Done, None));
    let loaded = loaded.restart();
    assert_eq!(loaded.plan().state, PlanState::Approved);
    let twice = rpc_error(loaded.app.start_task(&session(), &task(), seen + 1));
    assert_eq!(reason(&twice), PlanChangedReason::State);
}

#[test]
fn a_plan_nobody_writes_anymore_waits_once_you_use_its_steps() {
    let text = fs::read_to_string(sample_task_path("plan-waiting")).unwrap();
    let loaded = load_text(&text.replace(
        "state: waiting\n    revision",
        "state: writing\n    revision",
    ));
    let stopped = loaded.plan();
    assert_eq!(stopped.state, PlanState::Stopped);
    assert_eq!(loaded.listed(), (SessionState::Done, None));
    loaded.change(PlanChange::UseSteps);
    assert_eq!(
        loaded.next_state(),
        (SessionState::NeedsYou, Some(WaitsFor::Plan))
    );
    assert_eq!(loaded.plan().state, PlanState::Waiting);
    assert_eq!(loaded.plan().steps, stopped.steps);
}

#[test]
fn a_step_that_started_stays_and_the_next_one_changes() {
    let loaded = load("plan-running");
    let skip = |name: &str| PlanChange::Skip { step: step(name) };
    let error = rpc_error(loaded.app.change_plan(&session(), &task(), &skip("s3")));
    assert_eq!(reason(&error), PlanChangedReason::StepStarted);
    loaded.change(skip("s4"));
    assert_eq!(loaded.plan().steps[3].state, StepState::Skipped);
    assert_eq!(loaded.plan().repo_order(), [sync_service()]);
}

#[test]
fn got_it_closes_the_compare_and_the_session_is_done() {
    let loaded = load("compare-open");
    let compare = CompareId("c1".to_string());
    loaded
        .app
        .close_compare(&session(), &task(), &compare)
        .unwrap();
    assert_eq!(loaded.next_task().compares[0].state, CompareState::Closed);
    assert_eq!(loaded.next_state(), (SessionState::Done, None));
    let loaded = loaded.restart();
    assert_eq!(loaded.listed(), (SessionState::Done, None));
}

#[test]
fn a_secret_in_a_step_never_leaves_takod_or_reaches_the_file() {
    let token = sample::github_token();
    let value = sample::password();
    let text = fs::read_to_string(sample_task_path("plan-waiting")).unwrap();
    let text = text.replace("Wrap push()", &format!("Send {token} to push()"));
    let loaded = load_text(&text);
    loaded.store.set("deploy-password", &value).unwrap();
    let hidden = format!("Send {REDACTED} to push() in withRetry()");
    assert_eq!(loaded.plan().steps[0].text, hidden);
    loaded.change(PlanChange::Add {
        text: format!("Log in with {value}"),
        repo: None,
        after: Some(step("s1")),
    });
    let sent = loaded.next_task().plan.unwrap();
    assert_eq!(sent.steps[0].text, hidden);
    assert_eq!(sent.steps[1].text, format!("Log in with {REDACTED}"));
    let file = fs::read_to_string(task_file(loaded.home.path())).unwrap();
    assert!(!file.contains(&token), "{file}");
    assert!(!file.contains(&value), "{file}");
    assert_eq!(file.matches(REDACTED).count(), 2);
}

#[test]
fn errors_name_what_is_wrong() {
    let loaded = load("plan-waiting");
    let app = &loaded.app;
    let restore = PlanChange::Restore { step: step("s9") };
    for (error, kind, id) in [
        (
            rpc_error(app.change_plan(&SessionId("web".to_string()), &task(), &restore)),
            "session",
            "web",
        ),
        (
            rpc_error(app.change_plan(&session(), &TaskId("task-2".to_string()), &restore)),
            "task",
            "task-2",
        ),
        (
            rpc_error(app.change_plan(&session(), &task(), &restore)),
            "step",
            "s9",
        ),
        (
            rpc_error(app.close_compare(&session(), &task(), &CompareId("c9".to_string()))),
            "compare",
            "c9",
        ),
    ] {
        assert_eq!(error.code, code::NOT_FOUND);
        let data: NotFoundData = error.data_as().unwrap();
        assert_eq!((data.kind.as_str(), data.id.as_str()), (kind, id));
    }
    let elsewhere = PlanChange::Add {
        text: "Tidy up".to_string(),
        repo: Some(RepoId("github.com/example/docs".to_string())),
        after: None,
    };
    let error = rpc_error(app.change_plan(&session(), &task(), &elsewhere));
    assert_eq!(error.code, code::INVALID_PARAMS);
    assert_eq!(error.data_as::<InvalidParamsData>().unwrap().field, "repo");
}

#[test]
fn a_broken_task_file_shows_no_task_and_stays() {
    let loaded = load_text("task: [");
    assert_eq!(loaded.task(), None);
    assert_eq!(loaded.listed(), (SessionState::Done, None));
    assert_eq!(
        fs::read_to_string(task_file(loaded.home.path())).unwrap(),
        "task: ["
    );
}
