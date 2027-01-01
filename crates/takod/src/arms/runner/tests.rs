use std::ffi::OsString;
use std::fs;

use agent_client_protocol::v1::schema::StopReason;
use tako_protocol::Message;
use tako_protocol::task::{Plan, PlanState};
use tako_protocol::types::ClientKind;
use tako_testkit::sample_task;

use super::*;
use crate::config::Config;
use crate::sessions::file::{self, ArmRecord, SessionFile};
use crate::worktrees::Worktree;

type Answer = Result<PromptResponse, Error>;

fn turn_with(task: JoinHandle<TurnEnd>, sent_update: bool, is_canceled: bool) -> Turn {
    let sending = Sending::default();
    sending.send_unless_dropped(|| ());
    Turn {
        prompt: QueuedPrompt::Yours("Fix the bug".to_string()),
        task,
        was_answered: false,
        sending,
        sent_update,
        is_canceled,
    }
}

fn turn(sent_update: bool, is_canceled: bool) -> Turn {
    let task = tokio::spawn(std::future::pending());
    turn_with(task, sent_update, is_canceled)
}

async fn finished_turn(answer: Answer) -> Turn {
    let task = tokio::spawn(std::future::ready(Ok(Ended::from(answer))));
    while !task.is_finished() {
        tokio::task::yield_now().await;
    }
    turn_with(task, true, false)
}

#[tokio::test]
async fn a_turn_that_failed_sends_your_prompt_or_goes_on() {
    let prompt = turn(false, false).retry().unwrap();
    assert_eq!(prompt.text(), "Fix the bug");
    let go_on = turn(true, false).retry().unwrap();
    assert_eq!(go_on.text(), "Go on");
    assert_eq!(go_on.yours(), Some("Fix the bug"));
}

#[tokio::test]
async fn a_turn_you_canceled_isnt_sent_again() {
    assert_eq!(turn(false, true).retry(), None);
    assert_eq!(turn(true, true).retry(), None);
}

struct GoneAgent {
    home: tempfile::TempDir,
    daemon: Arc<Daemon>,
    app: mpsc::UnboundedReceiver<Vec<u8>>,
}

impl GoneAgent {
    fn new() -> GoneAgent {
        let home = tempfile::tempdir().unwrap();
        let sessions = home.path().join("sessions");
        fs::create_dir(&sessions).unwrap();
        let folders = vec![PathBuf::from("/repos/api")];
        let mut session = SessionFile::new(api(), PermissionMode::Ask, folders);
        session.arms = vec![record(worktree(home.path()))];
        file::write(&sessions, &session).unwrap();
        let daemon = Arc::new(Daemon::new(Config::new(home.path().to_path_buf())));
        let (arm, _) = daemon.arms().add(&api(), &api_repo(), "codex");
        assert_eq!(arm, codex());
        daemon.load_sessions();
        let (outbox, app) = mpsc::unbounded_channel();
        daemon.register(1, ClientKind::App, true, outbox);
        GoneAgent { home, daemon, app }
    }

    async fn runner(&self, turn: Turn) -> Runner {
        let place = Place::from(worktree(self.home.path()));
        let spec = spec(self.home.path());
        let spawned = process::spawn(&spec.start_plan().ok().unwrap(), place.folder()).unwrap();
        let (events_sender, events) = mpsc::unbounded_channel();
        let (client, driver) = client::connect(spawned.streams, events_sender.clone())
            .await
            .unwrap();
        spawned.process.stop().await;
        assert!(spawned.process.has_exited());
        let session = AgentSession {
            id: SessionId::new("agent-session-1"),
            config_options: Vec::new(),
            older_models: None,
            modes: None,
        };
        let id = session.id.clone();
        let model = arm_model::apply(&client, &id, "Codex", &spec.model, Vec::new())
            .await
            .unwrap();
        let fixes = ArmFixes::new(&self.daemon, &api(), &codex(), &place, None);
        Runner {
            fixes,
            rules_in_system_prompt: None,
            knowledge_above_a_prompt: None,
            daemon: Arc::clone(&self.daemon),
            gate: ArmGate::new(&spec, place.folder()),
            modes: ArmModes::start("Codex", None, session, spec.mode).unwrap(),
            spec,
            client,
            driver: Some(driver),
            process: spawned.process,
            capabilities: AgentCapabilities::default(),
            session: id,
            place,
            other_plain_folders: Vec::new(),
            model,
            events,
            marks: events_sender,
            batch: Batch::default(),
            flush_at: None,
            context: ContextMeter::default(),
            known_calls: KnownCalls::default(),
            opened: Opened::New,
            holds_work: true,
            old_thread: None,
            turn: Some(turn),
        }
    }

    fn notified(&mut self) -> Vec<String> {
        std::iter::from_fn(|| self.app.try_recv().ok())
            .filter_map(|line| Message::parse(line.strip_suffix(b"\n")?).ok())
            .filter_map(|message| match message {
                Message::Notification(notification) => Some(notification.method),
                _ => None,
            })
            .filter(|method| method.starts_with("arm."))
            .collect()
    }

    fn saved_queue(&self) -> Vec<QueuedPrompt> {
        let mut session = self.daemon.session_file(&api()).unwrap();
        session.arms.remove(0).queue
    }
}

fn api() -> TakoSessionId {
    TakoSessionId("api".to_string())
}

fn api_repo() -> RepoId {
    RepoId("github.com/acme/api".to_string())
}

fn codex() -> ArmId {
    ArmId("codex-1".to_string())
}

fn worktree(folder: &Path) -> Worktree {
    Worktree {
        worktree: folder.to_path_buf(),
        branch: "tako/api/codex-1".to_string(),
        base: "main".to_string(),
        base_branch: None,
    }
}

fn record(worktree: Worktree) -> ArmRecord {
    ArmRecord {
        arm: codex(),
        agent: "codex".to_string(),
        agent_session: Some("agent-session-1".to_string()),
        old_thread: None,
        repo: api_repo(),
        place: Some(Place::from(worktree)),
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

fn spec(folder: &Path) -> ArmSpec {
    ArmSpec {
        arm: codex(),
        session: api(),
        agent: "codex".to_string(),
        shown_name: "Codex".to_string(),
        repo: api_repo(),
        workplace: Workplace::Join(Place::from(worktree(folder))),
        other_folders: Vec::new(),
        mode: PermissionMode::Ask,
        modes: None,
        requests: None,
        deny: None,
        limits: None,
        rules: None,
        model: ModelPlan::default(),
        plan: Some(StartPlan {
            program: PathBuf::from("/bin/sleep"),
            args: vec!["30".to_string()],
            env: vec![("PATH".to_string(), OsString::from("/usr/bin:/bin"))],
            meta: serde_json::Map::new(),
        }),
        temp: folder.join("temp"),
        bot: None,
    }
}

#[tokio::test]
async fn an_answer_nobody_read_ends_the_turn_when_the_agent_exits() {
    let mut agent = GoneAgent::new();
    let turn = finished_turn(Ok(PromptResponse::new(StopReason::EndTurn))).await;
    let runner = agent.runner(turn).await;
    runner.crashed().await;
    assert_eq!(
        agent.notified(),
        [method::ARM_TURN_ENDED, method::ARM_FAILED]
    );
    assert_eq!(agent.saved_queue(), []);
}

#[tokio::test]
async fn an_error_nobody_read_keeps_the_prompt_when_the_agent_exits() {
    let mut agent = GoneAgent::new();
    let turn = finished_turn(Err(Error::internal_error())).await;
    let runner = agent.runner(turn).await;
    runner.crashed().await;
    assert_eq!(agent.notified(), [method::ARM_FAILED]);
    assert_eq!(agent.saved_queue(), [going_on()]);
}

#[tokio::test]
async fn an_error_that_ended_the_turn_isnt_read_twice() {
    let mut agent = GoneAgent::new();
    let turn = finished_turn(Err(Error::internal_error())).await;
    let mut runner = agent.runner(turn).await;
    let ended = turn_end(&mut runner.turn).await;
    assert!(matches!(runner.end_turn(ended), Flow::Crashed));
    runner.crashed().await;
    assert_eq!(agent.notified(), [method::ARM_FAILED]);
    assert_eq!(agent.saved_queue(), [going_on()]);
}

#[tokio::test]
async fn a_plan_stops_when_the_agent_that_writes_it_exits() {
    let agent = GoneAgent::new();
    let task = tasks::add_task(&agent.daemon, &api(), "Add retry.").unwrap();
    let mut plan = Plan {
        state: PlanState::Writing,
        revision: 0,
        ..sample_task("plan-waiting").plan.unwrap()
    };
    plan.by.as_mut().unwrap().arm = codex();
    tasks::set_plan(&agent.daemon, &api(), &task, plan).unwrap();
    let runner = agent.runner(turn(true, false)).await;
    runner.crashed().await;
    let plan = agent.daemon.task(&api()).unwrap().plan.unwrap();
    assert_eq!(plan.state, PlanState::Stopped);
}

fn going_on() -> QueuedPrompt {
    QueuedPrompt::Yours("Fix the bug".to_string()).going_on()
}
