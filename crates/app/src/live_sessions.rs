use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde_json::Value;
use tako_protocol::activity::{ActivityChanged, ActivityRow};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{
    ArmFailed, ArmHistoryResult, ArmId, ArmParams, ArmPaused, ArmStarted, ArmTurnEnded, ArmUpdate,
    ArmWaits, QUEUED, WORKTREE,
};
use tako_protocol::ask::FirstMessage;
use tako_protocol::mode::ArmMode;
use tako_protocol::model::{ArmModel, ModelSetting};
use tako_protocol::permission::{PermissionAsked, PermissionClosed, PermissionId};
use tako_protocol::session::{ArmPause, ArmState, SessionArm, SessionInfo};
use tako_protocol::story::StoryChanged;
use tako_protocol::task::TaskChanged;
use tako_protocol::trust::ArmConfig;
use tako_protocol::types::{NotFoundData, SessionId};
use tako_protocol::usage::ArmUsageChanged;
use tako_protocol::worktree::Worktree;
use tako_protocol::{CallError, method};

use crate::transcript::{Entry, Transcript};
use crate::worktrees::{CantList, Listing, LiveWorktrees, OlderChanges};

#[derive(Debug, Default)]
pub struct LiveSessions {
    sessions: BTreeMap<SessionId, LiveSession>,
    prompts: BTreeMap<SessionId, BTreeMap<PermissionId, PermissionAsked>>,
    worktrees: LiveWorktrees,
    stories: BTreeMap<SessionId, u64>,
}

#[derive(Debug)]
pub struct LiveSession {
    info: SessionInfo,
    activity: BTreeMap<u32, ActivityRow>,
    arms: BTreeMap<ArmId, LiveArm>,
}

#[derive(Debug, Default)]
pub struct LiveArm {
    transcript: Transcript,
    history: History,
    waiting: Vec<Waiting>,
    lost_history: bool,
    turn_failure: Option<ArmFailed>,
    starting: Option<Starting>,
    refusal: Option<Refusal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Starting {
    pub goes_on: bool,
    pub place: StartsIn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub reason: String,
    pub gone_worktree: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ending {
    EmptyTranscript,
    ArmFailed(ArmFailed, Option<Refusal>),
    TurnFailed(ArmFailed),
    StartingAgain(Starting),
    GettingReady { agent: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartsIn {
    ItsWorktree,
    ANewWorktree,
    YourFolder,
}

impl StartsIn {
    fn of(arm: &SessionArm) -> StartsIn {
        if arm.worktree.is_some() {
            StartsIn::ItsWorktree
        } else if arm.repo.is_a_folder() || arm.your_folder.is_some() {
            StartsIn::YourFolder
        } else {
            StartsIn::ANewWorktree
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum History {
    #[default]
    NotLoaded,
    Loading,
    Loaded,
}

#[derive(Debug, Clone, PartialEq)]
enum Waiting {
    Update(Value),
    TurnEnded(String),
}

impl LiveSessions {
    pub fn session(&self, session: &SessionId) -> Option<&LiveSession> {
        self.sessions.get(session)
    }

    pub fn clear(&mut self) {
        self.sessions.clear();
        self.prompts.clear();
        self.worktrees.clear();
        self.stories.clear();
    }

    pub fn worktrees_and_plain_folders(
        &self,
        session: &SessionId,
    ) -> impl Iterator<Item = &Worktree> {
        self.worktrees.of(session)
    }

    pub fn worktrees(&self, session: &SessionId) -> impl Iterator<Item = &Worktree> {
        let shown = self.worktrees_and_plain_folders(session);
        shown.filter(|shown| shown.since.is_none())
    }

    pub fn worktrees_are_listed(&self, session: &SessionId) -> bool {
        self.worktrees.are_listed(session)
    }

    pub fn worktree_listing(&self, session: &SessionId) -> Option<&Listing> {
        self.worktrees.listing(session)
    }

    pub fn older_changes(&self, session: &SessionId) -> Option<OlderChanges> {
        self.worktrees.older_changes(session)
    }

    pub fn story_revision(&self, session: &SessionId) -> u64 {
        self.stories.get(session).copied().unwrap_or_default()
    }

    pub fn start_listing_worktrees(&mut self, session: &SessionId) -> bool {
        self.worktrees.start_listing(session)
    }

    pub fn cant_list_worktrees(&mut self, session: &SessionId, cant: CantList) {
        self.worktrees.cant_list(session, cant);
    }

    pub fn list_worktrees(&mut self, session: &SessionId, listed: Vec<Worktree>) {
        self.worktrees.list(session, listed);
    }

    pub fn forget(&mut self, session: &SessionId) {
        self.sessions.remove(session);
        self.prompts.remove(session);
        self.stories.remove(session);
    }

    pub fn prompts(&self, session: &SessionId) -> impl Iterator<Item = &PermissionAsked> {
        self.prompts
            .get(session)
            .into_iter()
            .flat_map(BTreeMap::values)
    }

    pub fn ask(&mut self, asked: PermissionAsked) {
        self.prompts
            .entry(asked.session.clone())
            .or_default()
            .insert(asked.permission.clone(), asked);
    }

    pub fn close(&mut self, permission: &PermissionId) -> bool {
        let closed = self
            .prompts
            .values_mut()
            .any(|open| open.remove(permission).is_some());
        self.prompts.retain(|_, open| !open.is_empty());
        closed
    }

    pub fn apply_session(&mut self, info: SessionInfo) {
        match self.sessions.get_mut(&info.session) {
            Some(live) => live.replace_info(info),
            None => {
                self.sessions
                    .insert(info.session.clone(), LiveSession::new(info));
            }
        }
    }

    pub fn set_mode(&mut self, session: &SessionId, mode: PermissionMode) -> bool {
        match self.sessions.get_mut(session) {
            Some(live) => {
                live.info.mode = mode;
                true
            }
            None => false,
        }
    }

    pub fn set_model(&mut self, session: &SessionId, model: Option<ModelSetting>) -> bool {
        match self.sessions.get_mut(session) {
            Some(live) => {
                live.info.model = model;
                true
            }
            None => false,
        }
    }

    pub fn forget_first_message(&mut self, session: &SessionId) {
        if let Some(live) = self.sessions.get_mut(session) {
            live.info.first_message = None;
        }
    }

    pub fn apply_prompts(&mut self, session: &SessionId, prompts: Vec<PermissionAsked>) {
        if prompts.is_empty() {
            self.prompts.remove(session);
            return;
        }
        let open = prompts
            .into_iter()
            .map(|prompt| (prompt.permission.clone(), prompt))
            .collect();
        self.prompts.insert(session.clone(), open);
    }

    pub fn apply_all_prompts(&mut self, prompts: Vec<PermissionAsked>) {
        self.prompts.clear();
        for prompt in prompts {
            self.ask(prompt);
        }
    }

    pub fn start_history(&mut self, arm: &ArmId) -> bool {
        match self.live_arm_mut(arm) {
            Some(live) if live.history == History::NotLoaded => {
                live.history = History::Loading;
                true
            }
            _ => false,
        }
    }

    pub fn finish_history(&mut self, arm: &ArmId, history: &ArmHistoryResult) -> bool {
        match self.live_arm_mut(arm) {
            Some(live) if live.history == History::Loading => {
                live.lost_history = history.lost;
                live.load(&history.updates);
                true
            }
            _ => false,
        }
    }

    pub fn apply_activity(&mut self, session: &SessionId, rows: Vec<ActivityRow>) {
        if let Some(live) = self.sessions.get_mut(session) {
            live.activity = rows.into_iter().map(|row| (row.turn, row)).collect();
        }
    }

    fn activity_changed(&mut self, changed: ActivityChanged) -> bool {
        match self.sessions.get_mut(&changed.session) {
            Some(live) => {
                live.activity.insert(changed.row.turn, changed.row);
                true
            }
            None => false,
        }
    }

    pub fn drop_history(&mut self, arm: &ArmId) {
        if let Some(live) = self.live_arm_mut(arm)
            && live.history == History::Loading
        {
            live.history = History::NotLoaded;
            live.waiting.clear();
        }
    }

    pub fn start_again(&mut self, arm: &ArmId) -> bool {
        let Some(starting) = self.session_of_mut(arm).and_then(|live| live.way_back(arm)) else {
            return false;
        };
        if let Some(live) = self.live_arm_mut(arm) {
            live.starting = Some(starting);
            live.refusal = None;
        }
        true
    }

    pub fn refuse_start(&mut self, arm: &ArmId, error: &CallError) {
        if let Some(live) = self.live_arm_mut(arm)
            && live.starting.take().is_some()
        {
            live.refusal = Some(Refusal::from(error));
        }
    }

    pub fn note(&mut self, method: &str, params: Option<Value>) -> bool {
        match method {
            method::SESSION_CHANGED => read(params).map(|info| self.apply_session(info)).is_some(),
            method::TASK_CHANGED => read(params).is_some_and(|changed| self.task_changed(changed)),
            method::ARM_STARTED => read(params).is_some_and(|started| self.arm_started(started)),
            method::ARM_UPDATE => read(params).is_some_and(|update| self.arm_update(update)),
            method::ARM_TURN_STARTED => {
                read(params).is_some_and(|started| self.turn_started(started))
            }
            method::ARM_TURN_ENDED => read(params).is_some_and(|ended| self.turn_ended(ended)),
            method::ARM_FAILED => read(params).is_some_and(|failed| self.arm_failed(failed)),
            method::ARM_TURN_FAILED => read(params).is_some_and(|failed| self.turn_failed(failed)),
            method::ARM_WAITS => read(params).is_some_and(|waits| self.arm_waits(waits)),
            method::ARM_PAUSED => read(params).is_some_and(|paused| self.arm_paused(paused)),
            method::ARM_RESUMED => read(params).is_some_and(|resumed| self.arm_resumed(resumed)),
            method::ARM_STOPPED => read(params).is_some_and(|stopped| self.arm_stopped(stopped)),
            method::ARM_MODE => read(params).is_some_and(|mode| self.arm_mode(mode)),
            method::ARM_USAGE => read(params).is_some_and(|usage| self.arm_usage(usage)),
            method::ARM_MODEL => read(params).is_some_and(|model| self.arm_model(model)),
            method::WORKTREE_CHANGED => read(params)
                .map(|worktree| self.worktrees.change(worktree))
                .is_some(),
            method::STORY_CHANGED => read(params)
                .map(|changed| self.story_changed(changed))
                .is_some(),
            method::ACTIVITY_CHANGED => {
                read(params).is_some_and(|changed| self.activity_changed(changed))
            }
            method::PERMISSION_ASKED => read(params).map(|asked| self.ask(asked)).is_some(),
            method::PERMISSION_CLOSED => read::<PermissionClosed>(params)
                .is_some_and(|closed| self.close(&closed.permission)),
            _ => false,
        }
    }

    fn story_changed(&mut self, changed: StoryChanged) {
        let newest = self.stories.entry(changed.session).or_default();
        *newest = changed.revision.max(*newest);
    }

    fn task_changed(&mut self, changed: TaskChanged) -> bool {
        match self.sessions.get_mut(&changed.session) {
            Some(live) => {
                live.info.task = Some(changed.task);
                true
            }
            None => false,
        }
    }

    fn arm_started(&mut self, started: ArmStarted) -> bool {
        let Some(live) = self.sessions.get_mut(&started.session) else {
            return false;
        };
        let arm = LiveArm {
            history: History::Loaded,
            ..LiveArm::default()
        };
        live.arms.insert(started.arm.clone(), arm);
        if let Some(info) = live.arm_info_mut(&started.arm) {
            info.state = ArmState::Running;
            info.failure = None;
        }
        true
    }

    fn arm_update(&mut self, update: ArmUpdate) -> bool {
        self.live_arm_mut(&update.arm)
            .is_some_and(|arm| arm.take(Waiting::Update(update.update)))
    }

    fn turn_started(&mut self, started: ArmParams) -> bool {
        if let Some(arm) = self.live_arm_mut(&started.arm) {
            arm.turn_failure = None;
        }
        self.change_arm(&started.arm, |info| info.in_turn = true)
    }

    fn turn_ended(&mut self, ended: ArmTurnEnded) -> bool {
        let Some(live) = self.session_of_mut(&ended.arm) else {
            return false;
        };
        if let Some(info) = live.arm_info_mut(&ended.arm) {
            info.in_turn = false;
            info.waits_for = None;
        }
        if let Some(arm) = live.arms.get_mut(&ended.arm) {
            arm.take(Waiting::TurnEnded(ended.stop_reason));
        }
        true
    }

    fn arm_failed(&mut self, failed: ArmFailed) -> bool {
        let arm = failed.arm.clone();
        if let Some(live) = self.live_arm_mut(&arm) {
            live.turn_failure = None;
            live.starting = None;
            live.refusal = None;
        }
        self.change_arm(&arm, |info| {
            info.state = ArmState::Failed;
            info.in_turn = false;
            info.waits_for = None;
            info.paused = None;
            info.failure = Some(failed);
        })
    }

    fn turn_failed(&mut self, failed: ArmFailed) -> bool {
        let arm = failed.arm.clone();
        if let Some(live) = self.live_arm_mut(&arm) {
            live.turn_failure = Some(failed);
        }
        self.change_arm(&arm, |info| {
            info.in_turn = false;
            info.waits_for = None;
        })
    }

    fn arm_waits(&mut self, waits: ArmWaits) -> bool {
        self.change_arm(&waits.arm, |info| info.waits_for = waits.waits_for)
    }

    fn arm_paused(&mut self, paused: ArmPaused) -> bool {
        self.change_arm(&paused.arm, |info| {
            info.paused = Some(ArmPause {
                agent: paused.agent.clone(),
                until: paused.until.clone(),
            });
        })
    }

    fn arm_resumed(&mut self, resumed: ArmParams) -> bool {
        self.change_arm(&resumed.arm, |info| info.paused = None)
    }

    fn arm_stopped(&mut self, stopped: ArmParams) -> bool {
        if let Some(live) = self.live_arm_mut(&stopped.arm) {
            live.starting = None;
            live.refusal = None;
        }
        self.change_arm(&stopped.arm, |info| {
            info.state = ArmState::Stopped;
            info.in_turn = false;
            info.waits_for = None;
            info.paused = None;
            info.failure = None;
        })
    }

    fn arm_mode(&mut self, mode: ArmMode) -> bool {
        let arm = mode.arm.clone();
        self.change_arm(&arm, |info| info.mode = Some(mode))
    }

    fn arm_usage(&mut self, changed: ArmUsageChanged) -> bool {
        self.change_arm(&changed.arm, |info| info.usage = Some(changed.usage))
    }

    fn arm_model(&mut self, model: ArmModel) -> bool {
        let arm = model.arm.clone();
        self.change_arm(&arm, |info| info.model = Some(model))
    }

    fn change_arm(&mut self, arm: &ArmId, change: impl FnOnce(&mut SessionArm)) -> bool {
        let info = self
            .session_of_mut(arm)
            .and_then(|live| live.arm_info_mut(arm));
        match info {
            Some(info) => {
                change(info);
                true
            }
            None => false,
        }
    }

    fn live_arm_mut(&mut self, arm: &ArmId) -> Option<&mut LiveArm> {
        self.session_of_mut(arm)?.arms.get_mut(arm)
    }

    fn session_of_mut(&mut self, arm: &ArmId) -> Option<&mut LiveSession> {
        self.sessions.values_mut().find(|live| live.has_arm(arm))
    }
}

impl LiveSession {
    pub fn info(&self) -> &SessionInfo {
        &self.info
    }

    pub fn arm_info(&self, arm: &ArmId) -> Option<&SessionArm> {
        self.info.arms.iter().find(|info| &info.arm == arm)
    }

    pub fn first_message(&self) -> Option<&FirstMessage> {
        self.info
            .first_message
            .as_ref()
            .filter(|_| self.arms.is_empty())
    }

    pub fn arm(&self, arm: &ArmId) -> Option<&LiveArm> {
        self.arms.get(arm)
    }

    pub fn failure(&self, arm: &ArmId) -> Option<&ArmFailed> {
        if self.starting(arm).is_some() {
            return None;
        }
        let info = self.arm_info(arm)?;
        match info.state {
            ArmState::Failed => info.failure.as_ref(),
            _ => self.arm(arm)?.turn_failure.as_ref(),
        }
    }

    pub fn starting(&self, arm: &ArmId) -> Option<Starting> {
        self.arm(arm)?.starting
    }

    pub fn endings(&self, arm: &ArmId) -> Vec<Ending> {
        let waits_for_fetch = self
            .arm_info(arm)
            .filter(|info| info.waits_for_fetch && info.state == ArmState::Running);
        if let Some(info) = waits_for_fetch {
            let agent = info.agent.clone();
            return vec![Ending::GettingReady { agent }];
        }
        if let Some(starting) = self.starting(arm) {
            return vec![Ending::StartingAgain(starting)];
        }
        let (Some(info), Some(live)) = (self.arm_info(arm), self.arm(arm)) else {
            return Vec::new();
        };
        let Some(failure) = self.failure(arm).cloned() else {
            return Vec::new();
        };
        if info.state != ArmState::Failed {
            return vec![Ending::TurnFailed(failure)];
        }
        let is_empty = live.lost_history && live.transcript.entries().is_empty();
        let empty = is_empty.then_some(Ending::EmptyTranscript);
        let failed = Ending::ArmFailed(failure, live.refusal.clone());
        empty.into_iter().chain([failed]).collect()
    }

    pub fn activity(&self) -> impl DoubleEndedIterator<Item = &ActivityRow> {
        let mut rows: Vec<&ActivityRow> = self.activity.values().collect();
        rows.sort_by_key(|row| (&row.at, row.turn));
        rows.into_iter()
    }

    pub fn waits_for_the_limit(&self, arm: &ArmId) -> bool {
        let paused = self.arm_info(arm).is_some_and(|info| info.paused.is_some());
        let ends_with_your_prompt = self
            .arm(arm)
            .is_some_and(|live| matches!(live.transcript.entries().last(), Some(Entry::You(_))));
        paused && ends_with_your_prompt
    }

    fn new(info: SessionInfo) -> LiveSession {
        let arms = info
            .arms
            .iter()
            .map(|listed| (listed.arm.clone(), LiveArm::default()))
            .collect();
        LiveSession {
            info,
            activity: BTreeMap::new(),
            arms,
        }
    }

    fn way_back(&self, arm: &ArmId) -> Option<Starting> {
        let info = self.arm_info(arm)?;
        let uses_trusted_config =
            info.state == ArmState::Running && info.config == ArmConfig::OnAtNextStart;
        let can_start = info.state == ArmState::Failed || uses_trusted_config;
        (can_start && self.starting(arm).is_none()).then_some(Starting {
            goes_on: info.goes_on,
            place: StartsIn::of(info),
        })
    }

    fn follow_state(&mut self, listed: &SessionArm) {
        let way_back = self.way_back(&listed.arm);
        let was = self.arm_info(&listed.arm).map(|info| info.state);
        let Some(live) = self.arms.get_mut(&listed.arm) else {
            return;
        };
        match (was, listed.state) {
            (Some(ArmState::Failed), ArmState::Running) => {
                live.starting = live.starting.or(way_back);
            }
            (Some(ArmState::Failed), ArmState::Failed)
            | (Some(ArmState::Running), ArmState::Running) => {}
            _ => live.starting = None,
        }
        if listed.state != ArmState::Failed {
            live.refusal = None;
        }
    }

    fn replace_info(&mut self, info: SessionInfo) {
        self.arms
            .retain(|arm, _| info.arms.iter().any(|listed| &listed.arm == arm));
        for listed in &info.arms {
            self.arms.entry(listed.arm.clone()).or_default();
            self.follow_state(listed);
        }
        self.info = info;
    }

    fn has_arm(&self, arm: &ArmId) -> bool {
        self.arms.contains_key(arm) || self.arm_info(arm).is_some()
    }

    fn arm_info_mut(&mut self, arm: &ArmId) -> Option<&mut SessionArm> {
        self.info.arms.iter_mut().find(|info| &info.arm == arm)
    }
}

impl From<&CallError> for Refusal {
    fn from(error: &CallError) -> Refusal {
        let CallError::Rpc(error) = error else {
            return Refusal {
                reason: error.to_string(),
                gone_worktree: None,
            };
        };
        let gone_worktree = error
            .data_as::<NotFoundData>()
            .filter(|missing| missing.kind == WORKTREE)
            .map(|missing| PathBuf::from(missing.id));
        Refusal {
            reason: error.message.clone(),
            gone_worktree,
        }
    }
}

impl LiveArm {
    pub fn transcript(&self) -> &Transcript {
        &self.transcript
    }

    pub fn history(&self) -> History {
        self.history
    }

    fn take(&mut self, waiting: Waiting) -> bool {
        match self.history {
            History::NotLoaded => false,
            History::Loading => {
                self.waiting.push(waiting);
                false
            }
            History::Loaded => self.show(waiting),
        }
    }

    fn show(&mut self, waiting: Waiting) -> bool {
        match waiting {
            Waiting::Update(update) => self.transcript.apply(&update),
            Waiting::TurnEnded(stop_reason) if stop_reason == QUEUED => false,
            Waiting::TurnEnded(stop_reason) => {
                self.transcript.end_turn(&stop_reason);
                true
            }
        }
    }

    fn load(&mut self, updates: &[Value]) {
        self.transcript = Transcript::from_updates(updates);
        self.history = History::Loaded;
        let waiting = std::mem::take(&mut self.waiting);
        let mut already_shown = shown_in_history(updates, &waiting);
        for item in waiting {
            if matches!(item, Waiting::Update(_)) && already_shown > 0 {
                already_shown -= 1;
                continue;
            }
            self.show(item);
        }
    }
}

fn shown_in_history(history: &[Value], waiting: &[Waiting]) -> usize {
    let waiting_updates: Vec<&Value> = waiting
        .iter()
        .filter_map(|item| match item {
            Waiting::Update(update) => Some(update),
            Waiting::TurnEnded(_) => None,
        })
        .collect();
    let longest = history.len().min(waiting_updates.len());
    (0..=longest)
        .rev()
        .find(|&count| {
            history[history.len() - count..]
                .iter()
                .eq(waiting_updates[..count].iter().copied())
        })
        .unwrap_or(0)
}

fn read<T: DeserializeOwned>(params: Option<Value>) -> Option<T> {
    params.and_then(|params| serde_json::from_value(params).ok())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;
    use tako_protocol::model::ModelSource;
    use tako_protocol::storage::RepoId;
    use tako_protocol::trust::ArmConfig;
    use tako_testkit::sample_task;

    use tako_protocol::types::SessionTitle;

    use super::*;

    fn session_id() -> SessionId {
        SessionId("api".to_string())
    }

    fn arm_id() -> ArmId {
        ArmId("claude-code-1".to_string())
    }

    fn loaded(updates: Vec<Value>) -> ArmHistoryResult {
        ArmHistoryResult {
            updates,
            lost: false,
        }
    }

    fn arm_info() -> SessionArm {
        SessionArm {
            arm: arm_id(),
            agent: "claude-code".to_string(),
            repo: RepoId("github.com/acme/api".to_string()),
            worktree: Some(PathBuf::from(
                "/Users/example/.tako/worktrees/api/claude-code-1",
            )),
            branch: Some("tako/api/claude-code-1".to_string()),
            your_folder: None,
            state: ArmState::Running,
            mode: None,
            model: None,
            paused: None,
            in_turn: false,
            waits_for: None,
            waits_for_fetch: false,
            failure: None,
            goes_on: false,
            has_agent_session: true,
            prompt_waits: false,
            config: ArmConfig::On,
            usage: None,
        }
    }

    fn session_info(arms: Vec<SessionArm>) -> SessionInfo {
        SessionInfo {
            session: session_id(),
            title: SessionTitle::default(),
            folders: vec![PathBuf::from("/Users/example/repos/api")],
            scratch: None,
            repos: Vec::new(),
            mode: PermissionMode::Ask,
            only_reads: None,
            model: None,
            arms,
            first_message: None,
            task: None,
            pull_request: None,
        }
    }

    fn arm_mode() -> ArmMode {
        ArmMode {
            arm: arm_id(),
            mode: Some(PermissionMode::AcceptEdits),
            grayed_out: Vec::new(),
            reason: None,
            deny_warning: None,
        }
    }

    fn arm_model() -> ArmModel {
        ArmModel {
            arm: arm_id(),
            agent: "claude-code".to_string(),
            model: Some("sonnet".to_string()),
            effort: Some("low".to_string()),
            from: Some(ModelSource::Session),
            reason: None,
            grayed_out: Vec::new(),
        }
    }

    fn text(text: &str) -> Value {
        json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}})
    }

    fn your_prompt(text: &str) -> Value {
        json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": text}})
    }

    fn note(live: &mut LiveSessions, method: &str, params: Value) -> bool {
        live.note(method, Some(params))
    }

    fn update(live: &mut LiveSessions, update: Value) -> bool {
        note(
            live,
            method::ARM_UPDATE,
            json!({"arm": arm_id(), "update": update}),
        )
    }

    fn opened(arms: Vec<SessionArm>) -> LiveSessions {
        let mut live = LiveSessions::default();
        live.apply_session(session_info(arms));
        live
    }

    fn started() -> LiveSessions {
        let mut live = opened(vec![arm_info()]);
        let started = ArmStarted {
            arm: arm_id(),
            session: session_id(),
            agent: "claude-code".to_string(),
            folder: PathBuf::from("/Users/example/.tako/worktrees/api/claude-code-1"),
        };
        note(&mut live, method::ARM_STARTED, json!(started));
        live
    }

    fn session(live: &LiveSessions) -> &LiveSession {
        live.session(&session_id()).expect("the session isn't live")
    }

    fn info(live: &LiveSessions) -> &SessionArm {
        session(live)
            .arm_info(&arm_id())
            .expect("the arm isn't live")
    }

    fn entries(live: &LiveSessions) -> Vec<Entry> {
        session(live)
            .arm(&arm_id())
            .expect("the arm isn't live")
            .transcript()
            .entries()
            .to_vec()
    }

    #[test]
    fn a_late_app_gets_each_arm_from_session_get() {
        let paused = ArmPause {
            agent: "claude-code".to_string(),
            until: Some("2026-12-19T14:00:00Z".to_string()),
        };
        let arm = SessionArm {
            mode: Some(arm_mode()),
            model: Some(arm_model()),
            paused: Some(paused.clone()),
            in_turn: true,
            waits_for: None,
            waits_for_fetch: false,
            failure: None,
            goes_on: false,
            has_agent_session: true,
            prompt_waits: false,
            ..arm_info()
        };
        let live = opened(vec![arm]);
        assert_eq!(info(&live).mode, Some(arm_mode()));
        assert_eq!(info(&live).model, Some(arm_model()));
        assert_eq!(info(&live).paused, Some(paused));
        assert!(info(&live).in_turn);
        let arm = session(&live).arm(&arm_id()).unwrap();
        assert_eq!(arm.history(), History::NotLoaded);
    }

    #[test]
    fn session_changed_replaces_the_session_and_keeps_transcripts() {
        let mut live = started();
        update(&mut live, text("Hello."));
        let changed = SessionInfo {
            mode: PermissionMode::FullAccess,
            ..session_info(vec![arm_info()])
        };
        assert!(note(&mut live, method::SESSION_CHANGED, json!(changed)));
        assert_eq!(session(&live).info().mode, PermissionMode::FullAccess);
        assert_eq!(entries(&live), [Entry::Text("Hello.".to_string())]);
    }

    #[test]
    fn task_changed_replaces_the_task_of_a_live_session_only() {
        let changed = TaskChanged {
            session: session_id(),
            task: sample_task("plan-waiting"),
        };
        let mut live = LiveSessions::default();
        assert!(!note(&mut live, method::TASK_CHANGED, json!(changed)));
        live.apply_session(session_info(Vec::new()));
        assert_eq!(session(&live).info().task, None);
        assert!(note(&mut live, method::TASK_CHANGED, json!(changed)));
        assert_eq!(session(&live).info().task, Some(changed.task));
        let running = TaskChanged {
            session: session_id(),
            task: sample_task("plan-running"),
        };
        note(&mut live, method::TASK_CHANGED, json!(running));
        assert_eq!(session(&live).info().task, Some(running.task));
    }

    #[test]
    fn an_arm_gone_from_the_session_goes_from_the_app() {
        let mut live = started();
        note(
            &mut live,
            method::SESSION_CHANGED,
            json!(session_info(Vec::new())),
        );
        assert!(session(&live).arm(&arm_id()).is_none());
    }

    #[test]
    fn a_start_knows_whether_the_arm_has_a_worktree() {
        let folder = RepoId("folder/9f2c".to_string());
        for (worktree, repo, place) in [
            (arm_info().worktree, arm_info().repo, StartsIn::ItsWorktree),
            (None, arm_info().repo, StartsIn::ANewWorktree),
            (None, folder, StartsIn::YourFolder),
        ] {
            let failed = SessionArm {
                state: ArmState::Failed,
                goes_on: true,
                worktree,
                repo,
                ..arm_info()
            };
            let mut live = LiveSessions::default();
            live.apply_session(session_info(vec![failed]));
            assert!(live.start_again(&arm_id()));
            let starting = Starting {
                goes_on: true,
                place,
            };
            let session = live.session(&session_id()).unwrap();
            assert_eq!(session.starting(&arm_id()), Some(starting));
        }
    }

    #[test]
    fn an_arm_the_app_saw_start_shows_its_updates() {
        let mut live = started();
        assert!(update(&mut live, your_prompt("Add retry.")));
        assert!(note(
            &mut live,
            method::ARM_TURN_STARTED,
            json!({"arm": arm_id()})
        ));
        assert!(info(&live).in_turn);
        assert!(update(&mut live, text("Done.")));
        let ended = json!({"arm": arm_id(), "stop_reason": "end_turn"});
        assert!(note(&mut live, method::ARM_TURN_ENDED, ended));
        assert!(!info(&live).in_turn);
        assert_eq!(
            entries(&live),
            [
                Entry::You("Add retry.".to_string()),
                Entry::Text("Done.".to_string()),
                Entry::TurnEnded("end_turn".to_string()),
            ]
        );
    }

    #[test]
    fn arm_started_starts_the_transcript_over() {
        let mut live = started();
        update(&mut live, your_prompt("Add retry."));
        let started = json!({
            "arm": arm_id(),
            "session": session_id(),
            "agent": "claude-code",
            "folder": "/Users/example/.tako/worktrees/api/claude-code-1",
        });
        note(&mut live, method::ARM_STARTED, started);
        update(&mut live, your_prompt("Add retry."));
        assert_eq!(entries(&live), [Entry::You("Add retry.".to_string())]);
    }

    #[test]
    fn updates_for_an_arm_with_no_history_wait_for_arm_history() {
        let mut live = opened(vec![arm_info()]);
        assert!(!update(&mut live, text("Lost.")));
        assert!(entries(&live).is_empty());
        assert!(live.start_history(&arm_id()));
        assert!(live.finish_history(
            &arm_id(),
            &loaded(vec![your_prompt("Add retry."), text("Lost.")])
        ));
        assert_eq!(
            entries(&live),
            [
                Entry::You("Add retry.".to_string()),
                Entry::Text("Lost.".to_string()),
            ]
        );
    }

    #[test]
    fn updates_while_history_loads_apply_once_in_order() {
        let mut live = opened(vec![arm_info()]);
        assert!(live.start_history(&arm_id()));
        assert!(!live.start_history(&arm_id()));
        update(&mut live, text("B"));
        update(&mut live, text("C"));
        let ended = json!({"arm": arm_id(), "stop_reason": "end_turn"});
        note(&mut live, method::ARM_TURN_ENDED, ended);
        update(&mut live, your_prompt("Next."));
        assert!(entries(&live).is_empty());
        live.finish_history(
            &arm_id(),
            &loaded(vec![your_prompt("Go."), text("A"), text("B")]),
        );
        assert_eq!(
            entries(&live),
            [
                Entry::You("Go.".to_string()),
                Entry::Text("ABC".to_string()),
                Entry::TurnEnded("end_turn".to_string()),
                Entry::You("Next.".to_string()),
            ]
        );
        assert_eq!(
            session(&live).arm(&arm_id()).unwrap().history(),
            History::Loaded
        );
    }

    #[test]
    fn a_history_reply_after_arm_started_is_ignored() {
        let mut live = opened(vec![arm_info()]);
        live.start_history(&arm_id());
        let started = json!({
            "arm": arm_id(),
            "session": session_id(),
            "agent": "claude-code",
            "folder": "/Users/example/.tako/worktrees/api/claude-code-1",
        });
        note(&mut live, method::ARM_STARTED, started);
        update(&mut live, your_prompt("Add retry."));
        assert!(!live.finish_history(&arm_id(), &loaded(vec![text("Old.")])));
        assert_eq!(entries(&live), [Entry::You("Add retry.".to_string())]);
    }

    #[test]
    fn a_failed_history_load_can_load_again() {
        let mut live = opened(vec![arm_info()]);
        live.start_history(&arm_id());
        update(&mut live, text("Dropped."));
        live.drop_history(&arm_id());
        assert_eq!(
            session(&live).arm(&arm_id()).unwrap().history(),
            History::NotLoaded
        );
        assert!(live.start_history(&arm_id()));
        live.finish_history(&arm_id(), &loaded(vec![]));
        assert!(entries(&live).is_empty());
    }

    #[test]
    fn your_prompt_waits_for_the_limit_until_its_turn_starts() {
        let mut live = started();
        let paused = json!({"arm": arm_id(), "agent": "claude-code", "until": null});
        note(&mut live, method::ARM_PAUSED, paused);
        assert!(!session(&live).waits_for_the_limit(&arm_id()));
        update(&mut live, your_prompt("Add retry."));
        assert!(session(&live).waits_for_the_limit(&arm_id()));
        update(&mut live, text("On it."));
        assert!(!session(&live).waits_for_the_limit(&arm_id()));
    }

    #[test]
    fn a_turn_back_in_the_queue_ends_and_waits_for_the_limit() {
        let mut live = started();
        update(&mut live, your_prompt("Add retry."));
        note(
            &mut live,
            method::ARM_TURN_STARTED,
            json!({"arm": arm_id()}),
        );
        assert!(info(&live).in_turn);
        let ended = json!({"arm": arm_id(), "stop_reason": "queued"});
        note(&mut live, method::ARM_TURN_ENDED, ended);
        let paused = json!({"arm": arm_id(), "agent": "claude-code", "until": null});
        note(&mut live, method::ARM_PAUSED, paused);
        assert!(!info(&live).in_turn);
        assert_eq!(entries(&live), [Entry::You("Add retry.".to_string())]);
        assert!(session(&live).waits_for_the_limit(&arm_id()));
    }

    #[test]
    fn your_prompt_to_a_paused_arm_is_in_a_turn_only_once_it_starts() {
        let mut live = started();
        let paused = json!({"arm": arm_id(), "agent": "claude-code", "until": null});
        note(&mut live, method::ARM_PAUSED, paused);
        update(&mut live, your_prompt("Add retry."));
        assert!(!info(&live).in_turn);
        assert!(session(&live).waits_for_the_limit(&arm_id()));
        note(&mut live, method::ARM_RESUMED, json!({"arm": arm_id()}));
        assert!(!info(&live).in_turn);
        note(
            &mut live,
            method::ARM_TURN_STARTED,
            json!({"arm": arm_id()}),
        );
        assert!(info(&live).in_turn);
    }

    #[test]
    fn a_resumed_arm_doesnt_wait_for_the_limit() {
        let mut live = started();
        let paused = json!({"arm": arm_id(), "agent": "claude-code", "until": null});
        note(&mut live, method::ARM_PAUSED, paused);
        update(&mut live, your_prompt("Add retry."));
        note(&mut live, method::ARM_RESUMED, json!({"arm": arm_id()}));
        assert!(!session(&live).waits_for_the_limit(&arm_id()));
    }

    #[test]
    fn set_mode_changes_the_mode_of_a_live_session_only() {
        let mut live = LiveSessions::default();
        assert!(!live.set_mode(&session_id(), PermissionMode::FullAccess));
        live.apply_session(session_info(Vec::new()));
        assert!(live.set_mode(&session_id(), PermissionMode::FullAccess));
        assert_eq!(
            live.session(&session_id()).map(|live| live.info().mode),
            Some(PermissionMode::FullAccess)
        );
    }

    #[test]
    fn set_model_changes_and_clears_the_model_of_a_live_session_only() {
        let sonnet = ModelSetting {
            agent: Some("claude-code".to_string()),
            name: Some("sonnet".to_string()),
            effort: None,
        };
        let mut live = LiveSessions::default();
        assert!(!live.set_model(&session_id(), Some(sonnet.clone())));
        live.apply_session(session_info(Vec::new()));
        assert!(live.set_model(&session_id(), Some(sonnet.clone())));
        let model = |live: &LiveSessions| {
            live.session(&session_id())
                .and_then(|live| live.info().model.clone())
        };
        assert_eq!(model(&live), Some(sonnet));
        assert!(live.set_model(&session_id(), None));
        assert_eq!(model(&live), None);
    }

    #[test]
    fn mode_model_pause_and_stop_change_the_arm() {
        let mut live = started();
        assert!(note(&mut live, method::ARM_MODE, json!(arm_mode())));
        assert!(note(&mut live, method::ARM_MODEL, json!(arm_model())));
        let paused = json!({"arm": arm_id(), "agent": "claude-code", "until": null});
        assert!(note(&mut live, method::ARM_PAUSED, paused));
        assert_eq!(info(&live).mode, Some(arm_mode()));
        assert_eq!(info(&live).model, Some(arm_model()));
        assert_eq!(
            info(&live).paused,
            Some(ArmPause {
                agent: "claude-code".to_string(),
                until: None
            })
        );
        assert!(note(
            &mut live,
            method::ARM_RESUMED,
            json!({"arm": arm_id()})
        ));
        assert_eq!(info(&live).paused, None);
        assert!(note(
            &mut live,
            method::ARM_STOPPED,
            json!({"arm": arm_id()})
        ));
        assert_eq!(info(&live).state, ArmState::Stopped);
    }

    #[test]
    fn a_failed_arm_keeps_the_failure() {
        let mut live = started();
        let failed = ArmFailed {
            arm: arm_id(),
            code: -32000,
            message: "Claude Code exited.".to_string(),
            stderr: "boom".to_string(),
            at: "2026-12-21T09:42:00Z".to_string(),
        };
        assert!(note(&mut live, method::ARM_FAILED, json!(failed)));
        assert_eq!(info(&live).state, ArmState::Failed);
        assert_eq!(session(&live).failure(&arm_id()), Some(&failed));
    }

    #[test]
    fn the_next_turn_clears_the_error_of_a_failed_turn() {
        let mut live = started();
        let failed = ArmFailed {
            arm: arm_id(),
            code: -32603,
            message: "API Error: 500".to_string(),
            stderr: String::new(),
            at: "2026-12-21T09:42:00Z".to_string(),
        };
        assert!(note(&mut live, method::ARM_TURN_FAILED, json!(failed)));
        assert_eq!(info(&live).state, ArmState::Running);
        assert!(!info(&live).in_turn);
        assert_eq!(session(&live).failure(&arm_id()), Some(&failed));
        let turn = json!({"arm": arm_id()});
        assert!(note(&mut live, method::ARM_TURN_STARTED, turn));
        assert_eq!(session(&live).failure(&arm_id()), None);
    }

    fn prompt(permission: &str, arm: &str) -> PermissionAsked {
        PermissionAsked {
            permission: PermissionId(permission.to_string()),
            session: session_id(),
            arm: ArmId(arm.to_string()),
            tool_call: json!({"toolCallId": "call-1", "title": "pnpm test"}),
            options: json!([]),
            suggested: vec!["run(pnpm test *)".to_string()],
            repo_folder: None,
        }
    }

    fn open_prompts(live: &LiveSessions) -> Vec<&PermissionAsked> {
        live.prompts(&session_id()).collect()
    }

    #[test]
    fn prompts_open_and_close() {
        let mut live = started();
        let asked = prompt("p1", "claude-code-1");
        live.ask(asked.clone());
        assert_eq!(open_prompts(&live), [&asked]);
        let closed = json!({"permission": "p1", "outcome": "cancelled"});
        assert!(note(&mut live, method::PERMISSION_CLOSED, closed));
        assert!(open_prompts(&live).is_empty());
        assert!(open_prompts(&live).is_empty());
    }

    #[test]
    fn permission_list_replaces_the_open_prompts() {
        let mut live = started();
        live.ask(prompt("p1", "claude-code-1"));
        let listed = prompt("p2", "claude-code-1");
        live.apply_prompts(&session_id(), vec![listed.clone()]);
        assert_eq!(open_prompts(&live), [&listed]);
        live.apply_prompts(&session_id(), Vec::new());
        assert!(open_prompts(&live).is_empty());
    }

    #[test]
    fn the_list_of_every_prompt_replaces_all_open_prompts() {
        let mut live = LiveSessions::default();
        live.ask(prompt("p1", "codex-1"));
        let listed = prompt("p2", "codex-1");
        live.apply_all_prompts(vec![listed.clone()]);
        assert_eq!(open_prompts(&live), [&listed]);
        live.apply_all_prompts(Vec::new());
        assert!(open_prompts(&live).is_empty());
    }

    #[test]
    fn a_session_the_app_didnt_load_keeps_its_prompts() {
        let mut live = LiveSessions::default();
        let listed = prompt("p1", "codex-1");
        live.apply_prompts(&session_id(), vec![listed.clone()]);
        assert_eq!(open_prompts(&live), [&listed]);
        live.ask(prompt("p2", "codex-1"));
        assert_eq!(open_prompts(&live).len(), 2);
        assert!(live.close(&PermissionId("p1".to_string())));
        assert!(!live.close(&PermissionId("p1".to_string())));
    }

    #[test]
    fn notifications_for_arms_the_app_doesnt_know_change_nothing() {
        let mut live = LiveSessions::default();
        assert!(!update(&mut live, text("Nobody.")));
        assert!(!note(&mut live, method::ARM_MODE, json!(arm_mode())));
        assert!(!note(&mut live, method::ARM_UPDATE, json!({"bad": true})));
        assert!(!note(&mut live, method::STATUS_CHANGED, json!({})));
    }
}
