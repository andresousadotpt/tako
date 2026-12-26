use std::collections::BTreeSet;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use lsp_types::{PublishDiagnosticsParams, TextDocumentContentChangeEvent};
use tako_protocol::language_server::{
    LACKS_YOUR_SHELLS_PATH, LOOKING_FOR_THE_PROGRAM, Language, LanguageServer,
    LanguageServerColorsChanged, LanguageServerHintsChanged, LanguageServerProblems, OffReason,
    ServerState,
};
use tako_protocol::{RpcError, method};
use tokio::sync::{mpsc, oneshot};

use super::answers;
use super::check::{Check, Checked, Outcome, Watching};
use super::choices::{NeedsRepoCode, Verdict};
use super::client::{Client, Event};
use super::closed_files::{ClosedFile, WithProblems};
use super::list;
use super::place::Place;
use super::pool::{AfterCrash, ServerKey};
use super::program_files::LibrarySource;
use super::running::Running;
use super::sandbox::SandboxedPlan;
use super::start_options;
use super::watch::Change;
use crate::daemon::Daemon;

pub use super::running::{Answer, Ask, Question};

const NO_LAST_WORDS: &str = "It ended without an error message.";
const LOOKS_FOR_LONG: Duration = Duration::from_secs(1);

pub type Reply = oneshot::Sender<LanguageServer>;

pub enum Command {
    Open {
        place: Place,
        file: PathBuf,
        reply: Reply,
    },
    Edit {
        file: PathBuf,
        opening: u64,
        version: i32,
        changes: Vec<TextDocumentContentChangeEvent>,
    },
    Save {
        file: PathBuf,
    },
    Close {
        file: PathBuf,
    },
    Ask(Ask),
    LendClient {
        reply: oneshot::Sender<Client>,
    },
    Check {
        reply: Option<Reply>,
    },
    TryAgain {
        reply: Reply,
    },
    Stop {
        gone: oneshot::Sender<()>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Intent {
    Start,
    OnlyLook,
}

enum Step {
    Check {
        intent: Intent,
        checked: BoxFuture<'static, Checked>,
        looks_for_long: Option<BoxFuture<'static, ()>>,
    },
    MakeRoom {
        repo_code: bool,
        plan: Box<SandboxedPlan>,
        room: BoxFuture<'static, ()>,
    },
    HearLastWords(BoxFuture<'static, Option<String>>),
}

enum Progress {
    LooksForLong,
    Done(StepDone),
}

enum StepDone {
    Checked(Intent, Checked),
    HasRoom {
        repo_code: bool,
        plan: Box<SandboxedPlan>,
    },
    LastWords(Option<String>),
}

enum Next {
    Command(Command),
    Change(Change),
    Event(Event),
    LooksForLong,
    Done(StepDone),
    Unused,
}

type Ending = Shared<BoxFuture<'static, ()>>;

pub struct Server {
    daemon: Weak<Daemon>,
    key: ServerKey,
    place: Place,
    shown: LanguageServer,
    commands: mpsc::UnboundedReceiver<Command>,
    changed: mpsc::UnboundedSender<Change>,
    changes: mpsc::UnboundedReceiver<Change>,
    watching: Watching,
    step: Option<Step>,
    check_again: bool,
    libraries_changed: BTreeSet<PathBuf>,
    running: Option<Running>,
    ending: Option<Ending>,
    waiting: Vec<Ask>,
    wait_for_a_check: Vec<Ask>,
    replies: Vec<Reply>,
    with_problems: WithProblems,
}

pub fn not_asked_yet(place: &Place, language: Language) -> LanguageServer {
    LanguageServer {
        worktree: place.folder.clone(),
        language,
        program: list::program(language).to_string(),
        state: ServerState::Ask,
        reason: None,
        file: None,
        install: None,
        repo_code: false,
    }
}

impl Server {
    pub fn start(
        daemon: &Arc<Daemon>,
        key: ServerKey,
        place: Place,
        shown: LanguageServer,
    ) -> mpsc::UnboundedSender<Command> {
        let (sender, commands) = mpsc::unbounded_channel();
        let (changed, changes) = mpsc::unbounded_channel();
        let server = Server {
            daemon: Arc::downgrade(daemon),
            key,
            place,
            shown,
            commands,
            changed,
            changes,
            watching: None,
            step: None,
            check_again: false,
            libraries_changed: BTreeSet::new(),
            running: None,
            ending: None,
            waiting: Vec::new(),
            wait_for_a_check: Vec::new(),
            replies: Vec::new(),
            with_problems: WithProblems::default(),
        };
        tokio::spawn(server.serve());
        sender
    }

    async fn serve(mut self) {
        while let Some(next) = self.next().await {
            let Some(daemon) = self.daemon.upgrade() else {
                break;
            };
            match next {
                Next::Command(command) => self.handle(&daemon, command),
                Next::Change(change) => self.files_changed(&daemon, change),
                Next::Event(event) => self.heard(&daemon, event),
                Next::LooksForLong => self.looks_for_long(&daemon),
                Next::Done(done) => self.step_done(&daemon, done),
                Next::Unused => self.stop_if_unused(&daemon),
            }
            self.stop_watching_if_idle(&daemon);
        }
        if let Some(running) = self.running {
            running.client.stop().await;
        }
    }

    async fn next(&mut self) -> Option<Next> {
        let unused_at = self.unused_at();
        tokio::select! {
            command = self.commands.recv() => command.map(Next::Command),
            Some(change) = self.changes.recv() => Some(Next::Change(change)),
            event = next_event(&mut self.running) => Some(Next::Event(event)),
            progress = go_on(&mut self.step) => match progress {
                Progress::LooksForLong => Some(Next::LooksForLong),
                Progress::Done(done) => {
                    self.step = None;
                    Some(Next::Done(done))
                }
            },
            () = wait_until(unused_at) => Some(Next::Unused),
        }
    }

    fn unused_at(&self) -> Option<Instant> {
        self.running.as_ref()?;
        let daemon = self.daemon.upgrade()?;
        let unused_since = daemon.language_servers().unused_since(&self.key)?;
        Some(unused_since + daemon.config().language_servers.unused)
    }

    fn handle(&mut self, daemon: &Arc<Daemon>, command: Command) {
        match command {
            Command::Open { place, file, reply } => self.open(daemon, place, &file, reply),
            Command::Edit {
                file,
                opening,
                version,
                changes,
            } => {
                if let Some(running) = &mut self.running {
                    running.edit(&file, opening, version, changes);
                }
                self.start_if_stopped(daemon);
            }
            Command::Save { file } => {
                if let Some(running) = &self.running {
                    running.save(&file);
                }
                self.start_if_stopped(daemon);
            }
            Command::Close { file } => {
                if let Some(running) = &mut self.running {
                    running.close(&file);
                }
                if self.checks_the_whole_repo() {
                    self.with_problems.closed(&file);
                } else {
                    self.with_problems.forget(&file);
                }
            }
            Command::Ask(ask) => self.ask(daemon, ask),
            Command::LendClient { reply } => self.lend_client(reply),
            Command::Check { reply } => {
                self.replies.extend(reply);
                self.rules_changed(daemon);
            }
            Command::TryAgain { reply } => {
                self.replies.push(reply);
                if self.can_start() {
                    self.check(daemon, Intent::Start);
                }
                self.settle(daemon);
            }
            Command::Stop { gone } => self.stop(daemon, gone),
        }
    }

    fn open(&mut self, daemon: &Arc<Daemon>, place: Place, file: &Path, reply: Reply) {
        self.place = place;
        self.replies.push(reply);
        self.with_problems.opened(file);
        let has_checked_its_folders = self
            .watching
            .as_ref()
            .is_none_or(|watching| watching.covers(file));
        if let Some(running) = &mut self.running {
            if !has_checked_its_folders || running.lacks_the_project_of(file) {
                self.start_again(daemon);
            } else if let Some(text) = daemon.language_servers().text(file) {
                running.open(file, &text);
            }
        } else if self.can_start() && self.shown.state != ServerState::Failed {
            self.check(daemon, Intent::Start);
        }
        self.settle(daemon);
    }

    fn start_if_stopped(&mut self, daemon: &Arc<Daemon>) {
        let is_stopped = self.shown.state == ServerState::Stopped;
        if is_stopped && self.can_start() {
            self.check(daemon, Intent::Start);
        }
    }

    fn can_start(&self) -> bool {
        let is_free = match &self.step {
            None => true,
            Some(Step::Check { intent, .. }) => *intent == Intent::OnlyLook,
            Some(Step::MakeRoom { .. } | Step::HearLastWords(_)) => false,
        };
        is_free && self.running.is_none()
    }

    fn ask(&mut self, daemon: &Arc<Daemon>, ask: Ask) {
        let is_ready = self
            .running
            .as_ref()
            .is_some_and(|running| running.is_ready);
        if is_ready && ask.question.may_run_a_program(self.key.language) {
            self.ask_after_a_check(daemon, ask);
        } else {
            self.ask_now(daemon, ask);
        }
    }

    fn ask_after_a_check(&mut self, daemon: &Arc<Daemon>, ask: Ask) {
        self.wait_for_a_check
            .retain(|older| !ask.is_newer_than(older));
        self.wait_for_a_check.push(ask);
        if self.step.is_some() {
            self.check_again = true;
        } else {
            self.check(daemon, Intent::OnlyLook);
        }
    }

    fn ask_now(&mut self, daemon: &Arc<Daemon>, ask: Ask) {
        match &mut self.running {
            Some(running) if running.is_ready => {
                running.ask(daemon, &self.place, &self.key, ask);
            }
            _ => {
                self.waiting.retain(|older| !ask.is_newer_than(older));
                self.waiting.push(ask);
                self.start_if_stopped(daemon);
                self.settle(daemon);
            }
        }
    }

    fn lend_client(&self, reply: oneshot::Sender<Client>) {
        if let Some(running) = &self.running
            && running.is_ready
        {
            let _ = reply.send(running.client.clone());
        }
    }

    fn rules_changed(&mut self, daemon: &Arc<Daemon>) {
        if self.step.is_some() {
            self.check_again = true;
            return;
        }
        let waits_for_the_rules = matches!(
            self.shown.state,
            ServerState::Ask | ServerState::Off | ServerState::Changed | ServerState::NotInstalled
        );
        let has_texts = !daemon.language_servers().texts_of(&self.key).is_empty();
        let intent = if waits_for_the_rules && has_texts {
            Intent::Start
        } else {
            Intent::OnlyLook
        };
        self.check(daemon, intent);
        self.settle(daemon);
    }

    fn check(&mut self, daemon: &Arc<Daemon>, intent: Intent) {
        self.check_again = false;
        if daemon.language_servers().is_held(&self.key) {
            return;
        }
        let (looks_for_the_program, looks) = oneshot::channel();
        let check = Check {
            daemon: Arc::clone(daemon),
            place: self.place.clone(),
            language: self.key.language,
            watching: self.watching.clone(),
            changed: self.changed.clone(),
            finds_the_program: intent == Intent::Start,
            looks_for_the_program: Some(looks_for_the_program),
            libraries: LibrarySource::default(),
        };
        self.step = Some(Step::Check {
            intent,
            checked: check.run().boxed(),
            looks_for_long: Some(for_long(looks).boxed()),
        });
    }

    fn looks_for_long(&mut self, daemon: &Arc<Daemon>) {
        let reason = LOOKING_FOR_THE_PROGRAM.to_string();
        self.show(daemon, ServerState::Starting, Some(reason));
        self.answer_with_the_shown_state();
    }

    fn step_done(&mut self, daemon: &Arc<Daemon>, done: StepDone) {
        match done {
            StepDone::Checked(intent, checked) => {
                self.watching = checked.watching;
                if self.check_again {
                    self.check(daemon, intent);
                } else {
                    self.act_on(daemon, checked.outcome);
                    for ask in std::mem::take(&mut self.wait_for_a_check) {
                        self.ask_now(daemon, ask);
                    }
                }
            }
            StepDone::HasRoom { plan, .. }
                if self.check_again || self.has_opened_another_project(daemon, &plan) =>
            {
                self.check(daemon, Intent::Start);
            }
            StepDone::HasRoom { repo_code, plan } => self.start_program(daemon, repo_code, &plan),
            StepDone::LastWords(line) => {
                let reason = line.unwrap_or_else(|| NO_LAST_WORDS.to_string());
                self.show(daemon, ServerState::Failed, Some(reason));
                if self.check_again {
                    self.check(daemon, Intent::OnlyLook);
                }
            }
        }
        self.settle(daemon);
    }

    fn act_on(&mut self, daemon: &Arc<Daemon>, outcome: Outcome) {
        match outcome {
            Outcome::MayStart { repo_code, plan } => self.make_room(daemon, repo_code, plan),
            Outcome::Verdict(Verdict::MayRun { repo_code }) => self.may_run(daemon, repo_code),
            Outcome::Verdict(verdict) => {
                self.take_down(daemon);
                self.shown.repo_code = false;
                let (state, reason, file) = shown_verdict(verdict);
                self.show_with_file(daemon, state, reason, file);
            }
            Outcome::NotInstalled {
                lacks_your_shells_path,
            } => {
                self.take_down(daemon);
                let reason = lacks_your_shells_path.then(|| LACKS_YOUR_SHELLS_PATH.to_string());
                self.show(daemon, ServerState::NotInstalled, reason);
            }
            Outcome::Failed(reason) => {
                self.take_down(daemon);
                self.show(daemon, ServerState::Failed, Some(reason));
            }
        }
    }

    fn may_run(&mut self, daemon: &Arc<Daemon>, repo_code: bool) {
        match &self.running {
            Some(running) if running.repo_code != repo_code => {
                self.take_down(daemon);
                self.check(daemon, Intent::Start);
            }
            Some(_) => {}
            None => {
                let had_to_wait = matches!(
                    self.shown.state,
                    ServerState::Ask | ServerState::Off | ServerState::Changed
                );
                if had_to_wait {
                    self.show(daemon, ServerState::Stopped, None);
                }
            }
        }
    }

    fn make_room(&mut self, daemon: &Arc<Daemon>, repo_code: bool, plan: Box<SandboxedPlan>) {
        self.take_down(daemon);
        let one_too_many = daemon.language_servers().admit(&self.key);
        let ending = self.ending.clone();
        let fetch = plan.fetch.clone();
        self.libraries_changed.clear();
        let room = async move {
            if let Some(gone) = one_too_many {
                let _ = gone.await;
            }
            if let Some(ending) = ending {
                ending.await;
            }
            if let Some(fetch) = fetch {
                fetch.run().await;
            }
        };
        self.step = Some(Step::MakeRoom {
            repo_code,
            plan,
            room: room.boxed(),
        });
        self.shown.repo_code = repo_code;
        self.show(daemon, ServerState::Starting, None);
    }

    fn start_program(&mut self, daemon: &Arc<Daemon>, repo_code: bool, plan: &SandboxedPlan) {
        let open_files = self.open_files(daemon);
        match Running::start(self.key.language, repo_code, plan, open_files) {
            Ok(running) => {
                running.libraries_changed(mem::take(&mut self.libraries_changed));
                self.running = Some(running);
            }
            Err(error) => {
                daemon.language_servers().left(&self.key);
                self.show(daemon, ServerState::Failed, Some(error.to_string()));
            }
        }
    }

    fn has_opened_another_project(&self, daemon: &Arc<Daemon>, plan: &SandboxedPlan) -> bool {
        plan.projects.as_ref().is_some_and(|projects| {
            let mut open_files = self.open_files(daemon).into_iter();
            open_files.any(|file| projects.lack_the_one_of(&file))
        })
    }

    fn open_files(&self, daemon: &Arc<Daemon>) -> Vec<PathBuf> {
        let texts = daemon.language_servers().texts_of(&self.key);
        texts.into_iter().map(|(file, _)| file).collect()
    }

    fn heard(&mut self, daemon: &Arc<Daemon>, event: Event) {
        let Some(running) = &mut self.running else {
            return;
        };
        match event {
            Event::Initialized => {
                running.initialized(daemon.language_servers().texts_of(&self.key));
                self.clear_problems(daemon);
            }
            Event::HasReadTheRepo => running.has_read_the_repo(),
            Event::Problems(problems) => return self.show_problems(daemon, problems),
            Event::ProblemsInAClosedFile(file) => {
                return self.show_problems_of_a_closed_file(daemon, file);
            }
            Event::HintsChanged => {
                if running.shows_hints {
                    self.say_that_the_hints_changed(daemon);
                }
                return;
            }
            Event::ColorsChanged => {
                if running.shows_colors {
                    self.say_that_the_colors_changed(daemon);
                }
                return;
            }
            Event::Ended => return self.crashed(daemon),
        }
        self.answer_waiting_if_ready(daemon);
    }

    fn say_that_the_hints_changed(&self, daemon: &Arc<Daemon>) {
        let changed = LanguageServerHintsChanged {
            worktree: self.shown.worktree.clone(),
            language: self.shown.language,
        };
        daemon.notify_apps(method::LANGUAGE_SERVER_HINTS_CHANGED, changed);
    }

    fn say_that_the_colors_changed(&self, daemon: &Arc<Daemon>) {
        let changed = LanguageServerColorsChanged {
            worktree: self.shown.worktree.clone(),
            language: self.shown.language,
        };
        daemon.notify_apps(method::LANGUAGE_SERVER_COLORS_CHANGED, changed);
    }

    fn answer_waiting_if_ready(&mut self, daemon: &Arc<Daemon>) {
        let Some(running) = &mut self.running else {
            return;
        };
        if running.becomes_ready() {
            self.show(daemon, ServerState::Running, None);
            for ask in std::mem::take(&mut self.waiting) {
                self.ask(daemon, ask);
            }
        }
    }

    fn crashed(&mut self, daemon: &Arc<Daemon>) {
        let Some(running) = self.running.take() else {
            return;
        };
        let client = running.client.clone();
        self.end(running);
        let ending = self.ending.clone();
        let has_work =
            !self.waiting.is_empty() || !daemon.language_servers().texts_of(&self.key).is_empty();
        match daemon.language_servers().crashed(&self.key) {
            AfterCrash::StartAgain if has_work => {
                self.show(daemon, ServerState::Starting, None);
                self.check(daemon, Intent::Start);
            }
            AfterCrash::StartAgain => self.show(daemon, ServerState::Stopped, None),
            AfterCrash::GiveUp => {
                let daemon = Arc::clone(daemon);
                let last_words = async move {
                    if let Some(ending) = ending {
                        ending.await;
                    }
                    client.last_error_line(&daemon.secret_values())
                };
                self.check_again |= self.step.is_some();
                self.step = Some(Step::HearLastWords(last_words.boxed()));
            }
        }
        self.settle(daemon);
    }

    fn files_changed(&mut self, daemon: &Arc<Daemon>, change: Change) {
        match (change, self.key.language) {
            (Change::Files(files), _) => {
                if let Some(running) = &mut self.running {
                    running.files_changed(&files);
                }
            }
            (Change::Libraries(files), _) => match &self.running {
                Some(running) if running.has_other_projects_now() => self.start_again(daemon),
                Some(running) => running.libraries_changed(files),
                None => self.libraries_changed.extend(files),
            },
            (Change::Unknown, Language::Typescript) if self.running.is_some() => {
                self.start_again(daemon);
            }
            (Change::ProgramFiles | Change::Unknown, _) => self.rules_changed(daemon),
        }
    }

    fn start_again(&mut self, daemon: &Arc<Daemon>) {
        self.take_down(daemon);
        self.show(daemon, ServerState::Starting, None);
        self.check(daemon, Intent::Start);
    }

    fn stop_if_unused(&mut self, daemon: &Arc<Daemon>) {
        let is_unused = self
            .unused_at()
            .is_some_and(|unused_at| unused_at <= Instant::now());
        if is_unused {
            self.stop_running(daemon);
        }
    }

    fn stop(&mut self, daemon: &Arc<Daemon>, gone: oneshot::Sender<()>) {
        self.stop_running(daemon);
        let ending = self.ending.clone();
        tokio::spawn(async move {
            if let Some(ending) = ending {
                ending.await;
            }
            let _ = gone.send(());
        });
    }

    fn stop_running(&mut self, daemon: &Arc<Daemon>) {
        self.step = None;
        self.check_again = false;
        daemon.language_servers().left(&self.key);
        self.take_down(daemon);
        if matches!(
            self.shown.state,
            ServerState::Starting | ServerState::Running
        ) {
            self.show(daemon, ServerState::Stopped, None);
        }
        self.settle(daemon);
    }

    fn take_down(&mut self, daemon: &Arc<Daemon>) {
        if let Some(running) = self.running.take() {
            daemon.language_servers().left(&self.key);
            self.end(running);
        }
    }

    fn end(&mut self, running: Running) {
        let client = running.client;
        let ending = async move { client.stop().await }.boxed().shared();
        tokio::spawn(ending.clone());
        self.ending = Some(ending);
    }

    fn settle(&mut self, daemon: &Arc<Daemon>) {
        if !matches!(self.step, Some(Step::Check { .. } | Step::HearLastWords(_))) {
            self.answer_with_the_shown_state();
        }
        if self.step.is_none() && self.running.is_none() {
            daemon.language_servers().left(&self.key);
            let waiting = std::mem::take(&mut self.waiting).into_iter();
            for ask in waiting.chain(std::mem::take(&mut self.wait_for_a_check)) {
                let _ = ask.reply.send(Err(self.not_ready()));
            }
        }
    }

    fn answer_with_the_shown_state(&mut self) {
        for reply in self.replies.drain(..) {
            let _ = reply.send(self.shown.clone());
        }
    }

    fn not_ready(&self) -> RpcError {
        RpcError::language_server_not_ready(&self.shown)
    }

    fn show(&mut self, daemon: &Arc<Daemon>, state: ServerState, reason: Option<String>) {
        self.show_with_file(daemon, state, reason, None);
    }

    fn show_with_file(
        &mut self,
        daemon: &Arc<Daemon>,
        state: ServerState,
        reason: Option<String>,
        file: Option<String>,
    ) {
        self.shown.worktree.clone_from(&self.place.folder);
        self.shown.state = state;
        self.shown.reason = reason;
        self.shown.file = file.map(PathBuf::from);
        let is_missing = state == ServerState::NotInstalled && self.shown.reason.is_none();
        self.shown.install = is_missing.then(|| list::install(self.key.language).to_string());
        if daemon.language_servers().show(&self.key, &self.shown) {
            daemon.notify_apps(method::LANGUAGE_SERVER_CHANGED, &self.shown);
        }
        let keeps_problems = matches!(
            state,
            ServerState::Starting | ServerState::Running | ServerState::Stopped
        );
        if !keeps_problems {
            self.clear_problems(daemon);
        }
    }

    fn show_problems(&mut self, daemon: &Arc<Daemon>, published: PublishDiagnosticsParams) {
        let Some(file) = answers::file_path(&published.uri) else {
            return;
        };
        let Some(text) = daemon.language_servers().text(&file) else {
            return self.read_a_closed_file(&file, published);
        };
        let version = published.version.unwrap_or(text.document.version);
        let is_current = version == text.document.version
            && self
                .running
                .as_ref()
                .is_some_and(|running| running.has(&file, version));
        if !is_current || text.key != self.key {
            return;
        }
        let problems = answers::problems(published.diagnostics, &text.document.text);
        self.with_problems
            .sent_for_an_open_file(file, problems.len());
        let problems = LanguageServerProblems {
            path: text.path,
            version: Some(version),
            problems,
        };
        daemon.notify_apps(method::LANGUAGE_SERVER_PROBLEMS, problems);
    }

    fn checks_the_whole_repo(&self) -> bool {
        start_options::checks_the_whole_repo(self.key.language, self.shown.repo_code)
    }

    fn read_a_closed_file(&self, file: &Path, published: PublishDiagnosticsParams) {
        let running = self.running.as_ref();
        let closed_files = running.and_then(|running| running.closed_files());
        if let Some(closed_files) = closed_files
            && file.starts_with(&self.place.real_folder)
        {
            closed_files.read(published);
        }
    }

    fn show_problems_of_a_closed_file(&mut self, daemon: &Arc<Daemon>, found: ClosedFile) {
        let ClosedFile { path, problems } = found;
        if daemon.language_servers().text(&path).is_some() {
            return;
        }
        let to_send = self.with_problems.add_a_closed_file(&path, problems);
        let Some(problems) = to_send else {
            return;
        };
        let problems = LanguageServerProblems {
            path,
            version: None,
            problems,
        };
        daemon.notify_apps(method::LANGUAGE_SERVER_PROBLEMS, problems);
    }

    fn clear_problems(&mut self, daemon: &Arc<Daemon>) {
        for file in self.with_problems.take() {
            let text = daemon.language_servers().text(&file);
            let version = text.as_ref().map(|text| text.document.version);
            let none = LanguageServerProblems {
                path: text.map_or(file, |text| text.path),
                version,
                problems: Vec::new(),
            };
            daemon.notify_apps(method::LANGUAGE_SERVER_PROBLEMS, none);
        }
    }

    fn stop_watching_if_idle(&mut self, daemon: &Arc<Daemon>) {
        let is_down = self.running.is_none() && self.step.is_none();
        if is_down && daemon.language_servers().texts_of(&self.key).is_empty() {
            self.watching = None;
        }
    }
}

fn shown_verdict(verdict: Verdict) -> (ServerState, Option<String>, Option<String>) {
    match verdict {
        Verdict::Ask => (ServerState::Ask, None, None),
        Verdict::Off(reason) => (ServerState::Off, Some(off(reason)), None),
        Verdict::NeedsRepoCode(NeedsRepoCode { reason, file }) => {
            (ServerState::Off, Some(off(reason)), Some(file))
        }
        Verdict::Changed { path } => (ServerState::Changed, None, Some(path)),
        Verdict::MayRun { .. } => (ServerState::Stopped, None, None),
    }
}

fn off(reason: OffReason) -> String {
    reason.name().to_string()
}

async fn next_event(running: &mut Option<Running>) -> Event {
    match running {
        Some(running) => running.next_event().await,
        None => std::future::pending().await,
    }
}

async fn for_long(looks: oneshot::Receiver<()>) {
    match looks.await {
        Ok(()) => tokio::time::sleep(LOOKS_FOR_LONG).await,
        Err(_) => std::future::pending().await,
    }
}

async fn when_it_looks_for_long(looks_for_long: &mut Option<BoxFuture<'static, ()>>) {
    match looks_for_long {
        Some(looks) => {
            looks.await;
            *looks_for_long = None;
        }
        None => std::future::pending().await,
    }
}

async fn go_on(step: &mut Option<Step>) -> Progress {
    let done = match step {
        Some(Step::Check {
            intent,
            checked,
            looks_for_long,
        }) => tokio::select! {
            checked = checked => StepDone::Checked(*intent, checked),
            () = when_it_looks_for_long(looks_for_long) => return Progress::LooksForLong,
        },
        Some(Step::MakeRoom {
            repo_code,
            plan,
            room,
        }) => {
            room.await;
            StepDone::HasRoom {
                repo_code: *repo_code,
                plan: plan.clone(),
            }
        }
        Some(Step::HearLastWords(line)) => StepDone::LastWords(line.await),
        None => std::future::pending().await,
    };
    Progress::Done(done)
}

async fn wait_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}
