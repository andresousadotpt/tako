use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::arm::{ArmId, ArmStartParams};
use tako_protocol::learning_session::Learn;
use tako_protocol::loop_file::{LoopEntry, LoopStage};
use tako_protocol::model::ModelSetting;
use tako_protocol::repo_settings::LearningDial;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{
    ArmOff, Intent, LoopCantStartData, LoopChoice, Plan, PlanArm, PlanState, TaskId, WhyNoLoop,
};
use tako_protocol::types::SessionId;
use time::OffsetDateTime;

use super::cast::{Cast, LeftOut, Part, find_loop, folders_of, loop_for, without_scratch};
use super::choice::{self, Choice, Defaults};
use super::for_task::{ForThisTask, PickedBy};
use super::read_prompt::{self, Reading, Sources};
use super::record::TaskRun;
use super::run::{Run, RunState, Stopped};
use super::{runner, stakes};
use crate::arm_file_methods::read_definitions;
use crate::arm_methods::your_folder;
use crate::arms::place::Place;
use crate::arms::workplace;
use crate::daemon::Daemon;
use crate::definitions::Places;
use crate::definitions::arm::Arm;
use crate::definitions::loop_file::Loop;
use crate::learning::{LearningOfRun, asks_after_a_session, dial_of};
use crate::learning_session::{self, LearningRun};
use crate::session_methods::{Identified, identify_folders, identify_folders_of};
use crate::sessions::file::SessionFile;
use crate::worktrees::NewWorktree;
use crate::{repo_settings, scratch, tasks};

pub const DEFAULT_LOOP: &str = "default_loop";
pub(super) const EVERY_ARM_IS_OFF: &str = "Every arm in this loop is off.";
const STARTS_WITH_A_GATE: &str = "This loop starts with a gate. Put a stage before it.";
const NO_LOOP_TEACHES: &str = "This loop doesn't teach. Pick one with the intent learning.";
const ONE_LOOP_AT_A_TIME: &str =
    "A loop already runs in this session. Stop it, or start a new session.";

pub enum Started {
    Loop(ArmId),
    NoLoop { prompt: String },
}

pub async fn runs_by_default(
    daemon: &Arc<Daemon>,
    folders: Vec<PathBuf>,
) -> Result<Option<String>, RpcError> {
    let identified = identify_folders(daemon, folders).await;
    let repos: Vec<RepoId> = identified
        .repos
        .into_iter()
        .filter_map(|(_, repo)| repo)
        .collect();
    let choice = choice::choose("", defaults(daemon, None, &repos).await?, |_| false);
    Ok((!choice.is_auto()).then_some(choice.runs))
}

pub async fn start(daemon: &Arc<Daemon>, params: &ArmStartParams) -> Result<Started, RpcError> {
    if params.arm_file.is_some() || params.worktree_of.is_some() {
        return Ok(Started::NoLoop {
            prompt: params.prompt.clone(),
        });
    }
    let learn = params.learn.clone();
    let learn = learn.map(learning_session::checked).transpose()?;
    let file = daemon.session_file(&params.session)?;
    let identified = identify_folders_of(daemon, &file).await?;
    let own_scratch = scratch::own_folder(&daemon.config().home, &file);
    let picked_repo = learn.as_ref().and_then(|learn| learn.topic.repo.as_ref());
    let repo = params.repo.as_ref().or(picked_repo);
    let all_folders = folders_of(&identified, repo);
    let folders = without_scratch(all_folders, own_scratch.as_deref());
    if let Some(error) = identified
        .why_git_doesnt_run()
        .filter(|_| folders.is_empty())
    {
        return Err(error);
    }
    let paths = folders.iter().map(|(folder, _)| folder.clone()).collect();
    let loops = read_definitions(daemon, paths, Places::read_loops).await?;
    let repos: Vec<RepoId> = folders.iter().map(|(_, repo)| repo.clone()).collect();
    let defaults = defaults(daemon, file.loop_name.clone(), &repos).await?;
    let choice = choice::choose(&params.prompt, defaults, |name| {
        find_loop(&loops, name).is_some()
    });
    let choice = match &learn {
        Some(learn) => {
            with_a_loop_that_teaches(choice, learn, &loops, &daemon.config().auto_picks_from)?
        }
        None => choice,
    };
    let picked_by = if choice.is_auto() {
        PickedBy::Auto
    } else {
        PickedBy::You
    };
    let has_words = !choice.prompt.is_empty() || !choice.is_for_this_task();
    let mut reading = reading(daemon, &choice.prompt, params.open_file.clone(), &folders).await?;
    let area = reading.found.area.as_deref();
    let now = OffsetDateTime::now_utc();
    let has_a_folder_of_yours = folders
        .iter()
        .any(|(folder, _)| Some(folder) != own_scratch.as_ref());
    reading.found.known = if has_a_folder_of_yours {
        daemon.learner().knows(&repos, area, now)
    } else {
        daemon.learner().knows_the_concepts_in(&choice.prompt, now)
    };
    let choice = if choice.is_auto() && has_words {
        let from = &daemon.config().auto_picks_from;
        match loop_auto_picks(&loops, from, reading.found.intent) {
            Some(picked) => choice.auto_picks(&picked.name),
            None => {
                return Ok(Started::NoLoop {
                    prompt: choice.prompt,
                });
            }
        }
    } else {
        choice
    };
    if has_a_loop_running(daemon, &params.session, learn.is_some()) {
        return if choice.is_for_this_task() {
            Err(RpcError::invalid_request(ONE_LOOP_AT_A_TIME))
        } else {
            Ok(Started::NoLoop {
                prompt: choice.prompt,
            })
        };
    }
    if choice.prompt.is_empty() {
        let message = format!("Say what to do after /{}.", choice.runs);
        return Err(RpcError::invalid_request(message));
    }
    let for_task = ForThisTask::new(reading, picked_by, folders.len());
    let cast = Cast::read(daemon, &params.session, &folders).await?;
    let cast = cast.for_task(for_task.clone());
    let picked = pick(&loops, &cast, choice.shown())?;
    let dial = dial_of(daemon, &repos).await?;
    let learns = learns(daemon, learn, &picked, dial, &choice.prompt, &folders)?;
    daemon.add_repos(&params.session, &identified.repos);
    let beginning = Beginning {
        session: &params.session,
        agent: &params.agent,
        file: &file,
        folders: &folders,
        cast: &cast,
        picked: &picked,
        for_task: &for_task,
        dial,
        has_a_retro: asks_after_a_session(daemon),
    };
    let places = beginning.places(daemon, &identified).await?;
    learning_session::gives_back_the_earlier_question(daemon, &params.session);
    let task = tasks::add_task(daemon, &params.session, &choice.prompt)?;
    tasks::set_plan(
        daemon,
        &params.session,
        &task,
        beginning.plan(daemon, &choice.shown()),
    )?;
    let run = beginning.run(task, choice.prompt, places, learns);
    learning_session::stays_out_of_pull_requests(daemon, &run);
    let first = runner::begin(daemon, run, cast).await?;
    Ok(Started::Loop(first))
}

fn with_a_loop_that_teaches(
    choice: Choice,
    learn: &Learn,
    loops: &Places<Loop>,
    shipped: &[Loop],
) -> Result<Choice, RpcError> {
    let prompt = if choice.prompt.trim().is_empty() {
        learn.topic.name.clone()
    } else {
        choice.prompt.clone()
    };
    if choice.is_for_this_task() {
        return Ok(Choice { prompt, ..choice });
    }
    let own = loop_for(loops, shipped, Intent::Learning);
    let own = own.ok_or_else(|| RpcError::invalid_request(NO_LOOP_TEACHES))?;
    let LoopChoice { runs, levels } = choice::picked_for_this_task(choice.shown(), &own.name);
    Ok(Choice {
        runs,
        levels,
        prompt,
    })
}

pub(super) fn teaches_you(picked: &Loop) -> bool {
    picked.fields.intent == Some(Intent::Learning)
}

fn traces_a_path_with_you(picked: &Loop, dial: LearningDial) -> bool {
    let fields = &picked.fields;
    let has_a_trace = || fields.stages().any(learning_session::is_the_trace);
    fields.intent == Some(Intent::Explore)
        && has_a_trace()
        && !LearningOfRun::new(dial, fields).just_ships()
}

pub(super) fn learns(
    daemon: &Daemon,
    learn: Option<Learn>,
    picked: &Loop,
    dial: LearningDial,
    prompt: &str,
    folders: &[(PathBuf, RepoId)],
) -> Result<Option<LearningRun>, RpcError> {
    let from_your_level = |own: LearningRun| {
        let level = daemon.learner().level_of(&own.topic);
        own.at_level(level)
    };
    let named_in = |text: &str| {
        folders.iter().find_map(|(folder, repo)| {
            let files = read_prompt::files_named_in(text, folder);
            (!files.is_empty()).then(|| (repo.clone(), files))
        })
    };
    match learn {
        Some(_) if !teaches_you(picked) => Err(RpcError::invalid_request(NO_LOOP_TEACHES)),
        Some(learn) if learn.is_only_a_name() => {
            let named = named_in(&learn.topic.name);
            let own = LearningRun::about(&learn.topic.name, named);
            let minutes = learn.minutes;
            Ok(Some(from_your_level(LearningRun { minutes, ..own })))
        }
        Some(learn) => Ok(Some(from_your_level(LearningRun::of_the_pick(learn)))),
        None if teaches_you(picked) || traces_a_path_with_you(picked, dial) => {
            let own = LearningRun::about(prompt, named_in(prompt));
            Ok(Some(from_your_level(own)))
        }
        None => Ok(None),
    }
}

pub(super) async fn reading(
    daemon: &Arc<Daemon>,
    prompt: &str,
    open_file: Option<PathBuf>,
    folders: &[(PathBuf, RepoId)],
) -> Result<Reading, RpcError> {
    let repos: Vec<RepoId> = folders.iter().map(|(_, repo)| repo.clone()).collect();
    let your_high_stakes = stakes::your_paths(daemon, repos).await?;
    let folders: Vec<PathBuf> = folders.iter().map(|(folder, _)| folder.clone()).collect();
    let prompt = prompt.to_string();
    let read = move || {
        read_prompt::read(
            &prompt,
            &Sources {
                folders: &folders,
                open_file: open_file.as_deref(),
                your_high_stakes: &your_high_stakes,
            },
        )
    };
    tokio::task::spawn_blocking(read)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))
}

pub(super) fn loop_auto_picks(
    loops: &Places<Loop>,
    shipped: &[Loop],
    intent: Intent,
) -> Option<Loop> {
    let own = loop_for(loops, shipped, intent);
    let without_a_learning_loop = || {
        (intent == Intent::Learning)
            .then(|| loop_for(loops, shipped, Intent::Research))
            .flatten()
    };
    own.or_else(without_a_learning_loop)
}

pub(super) struct Beginning<'a> {
    pub(super) session: &'a SessionId,
    pub(super) agent: &'a str,
    pub(super) file: &'a SessionFile,
    pub(super) folders: &'a [(PathBuf, RepoId)],
    pub(super) cast: &'a Cast,
    pub(super) picked: &'a Loop,
    pub(super) for_task: &'a ForThisTask,
    pub(super) dial: LearningDial,
    pub(super) has_a_retro: bool,
}

impl Beginning<'_> {
    async fn places(
        &self,
        daemon: &Arc<Daemon>,
        identified: &Identified,
    ) -> Result<Vec<(RepoId, Place)>, RpcError> {
        let named_after = self.names_the_worktrees(daemon);
        let mut places = Vec::new();
        for (folder, repo) in self.folders {
            let place = match your_folder(identified, repo, folder) {
                Some(place) => place,
                None => {
                    let home = &daemon.config().home;
                    let session = self.session;
                    let new = NewWorktree::for_arm(home, folder, repo, session, &named_after);
                    workplace::make_worktree(daemon, session, repo, &new)
                        .await
                        .map_err(RpcError::internal)?
                }
            };
            places.push((repo.clone(), place));
        }
        Ok(places)
    }

    fn names_the_worktrees(&self, daemon: &Daemon) -> ArmId {
        let stages = self.picked.fields.stages();
        let parts: Vec<Part> = stages.flat_map(|stage| self.cast.parts(stage)).collect();
        let writer = parts.iter().find(|part| part.arm.may_edit());
        let writer = writer.or(parts.first());
        let name = writer.map_or_else(|| self.picked.name.clone(), |part| part.arm.name.clone());
        ArmId(format!(
            "{name}-{}",
            tasks::next_number(daemon, self.session)
        ))
    }

    pub(super) fn plan(&self, daemon: &Daemon, choice: &LoopChoice) -> Plan {
        let has_a_gate = self.picked.fields.entries.contains(&LoopEntry::PlanGate);
        Plan {
            state: if has_a_gate {
                PlanState::Writing
            } else {
                PlanState::Approved
            },
            revision: 0,
            by: None,
            found: self.for_task.found.clone(),
            loop_choice: choice.clone(),
            arms: PlanRows {
                file: self.file,
                cast: self.cast,
                model: self.picked.fields.model.clone(),
                for_task: self.for_task,
            }
            .of(daemon, self.picked.fields.stages()),
            steps: Vec::new(),
            stakes_went_up: None,
        }
    }

    pub(super) fn run(
        &self,
        task: TaskId,
        prompt: String,
        places: Vec<(RepoId, Place)>,
        learns: Option<LearningRun>,
    ) -> TaskRun {
        let entries = self.picked.fields.entries.clone();
        let mut run = Run::new(self.picked.name.clone(), entries);
        if learns.is_some() {
            run = run.waits_in(&learning_session::stages_of_yours(self.has_a_retro));
        }
        TaskRun {
            task,
            session: self.session.clone(),
            agent: self.agent.to_string(),
            prompt,
            model: self.picked.fields.model.clone(),
            places,
            is_starting: true,
            plans_again: false,
            for_task: self.for_task.clone(),
            learning: LearningOfRun::new(self.dial, &self.picked.fields),
            learns,
            run,
            arms: Vec::new(),
            beside: BTreeMap::new(),
            words: Vec::new(),
            waiting: Vec::new(),
            for_a_bot: false,
        }
    }
}

pub(super) struct PlanRows<'a> {
    pub file: &'a SessionFile,
    pub cast: &'a Cast,
    pub model: Option<ModelSetting>,
    pub for_task: &'a ForThisTask,
}

impl PlanRows<'_> {
    pub fn of<'a>(
        &self,
        daemon: &Daemon,
        stages: impl Iterator<Item = &'a LoopStage>,
    ) -> Vec<PlanArm> {
        stages
            .flat_map(|stage| self.of_stage(daemon, stage))
            .collect()
    }

    fn of_stage(&self, daemon: &Daemon, stage: &LoopStage) -> Vec<PlanArm> {
        let mut rows: Vec<PlanArm> = Vec::new();
        for Part { arm, repo } in self.cast.parts(stage) {
            match rows.iter_mut().find(|row| row.arm_file == arm.name) {
                Some(row) => row.repos.push(repo),
                None => rows.push(self.row(daemon, stage, &arm, repo, None)),
            }
        }
        for LeftOut { arm, repo, off } in self.cast.left_out(stage) {
            match rows.iter_mut().find(|row| row.arm_file == arm.name) {
                Some(row) if row.off.is_some() => {
                    row.repos.push(repo);
                    row.off = row.off.take().map(|before| off_in_both(before, off));
                }
                Some(_) => {}
                None => rows.push(self.row(daemon, stage, &arm, repo, Some(off))),
            }
        }
        rows
    }

    fn row(
        &self,
        daemon: &Daemon,
        stage: &LoopStage,
        arm: &Arm,
        repo: RepoId,
        off: Option<ArmOff>,
    ) -> PlanArm {
        let model = runner::levels(arm, stage, self.model.clone(), self.for_task)
            .with_session(daemon, self.file)
            .resolve();
        PlanArm {
            stage: capitalized(&stage.name),
            arm_file: arm.name.clone(),
            name: arm.shown(),
            repos: vec![repo],
            swaps: Vec::new(),
            model: model
                .as_ref()
                .map(|model| model.setting.clone())
                .unwrap_or_default(),
            model_from: model.map(|model| model.from),
            off,
        }
    }
}

fn off_in_both(before: ArmOff, now: ArmOff) -> ArmOff {
    match (before, now) {
        (ArmOff::Repos(mut repos), ArmOff::Repos(more)) => {
            repos.extend(more);
            ArmOff::Repos(repos)
        }
        (ArmOff::Repos(_), wider) => wider,
        (wider, _) => wider,
    }
}

pub(super) fn pick(
    loops: &Places<Loop>,
    cast: &Cast,
    choice: LoopChoice,
) -> Result<Loop, RpcError> {
    let cant_start = |message: String, why: WhyNoLoop| {
        let loop_choice = choice.clone();
        RpcError::loop_cant_start(message, LoopCantStartData { loop_choice, why })
    };
    let picked = match find_loop(loops, &choice.runs) {
        Some(Ok(picked)) => picked,
        Some(Err(error)) => {
            return Err(cant_start(
                error.message.clone(),
                WhyNoLoop::BrokenFile { error },
            ));
        }
        None => {
            let message = format!("No loop is named {}.", choice.runs);
            return Err(cant_start(message, WhyNoLoop::Other));
        }
    };
    if !matches!(picked.fields.entries.first(), Some(LoopEntry::Stage(_))) {
        let message = STARTS_WITH_A_GATE.to_string();
        return Err(cant_start(message, WhyNoLoop::Other));
    }
    if !picked.fields.stages().any(|stage| cast.plays(stage)) {
        let message = EVERY_ARM_IS_OFF.to_string();
        return Err(cant_start(message, WhyNoLoop::EveryArmIsOff));
    }
    Ok(picked)
}

pub fn capitalized(name: &str) -> String {
    let mut letters = name.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn has_a_loop_running(daemon: &Daemon, session: &SessionId, you_picked_a_topic: bool) -> bool {
    let run = daemon.runs().get(session);
    run.is_some_and(|run| {
        let has_no_source = RunState::Stopped {
            why: Stopped::NoSource,
        };
        let you_picked_another =
            you_picked_a_topic && run.learns.is_some() && run.run.state == RunState::WaitsForGo;
        run.run.state != RunState::Done && run.run.state != has_no_source && !you_picked_another
    })
}

async fn defaults(
    daemon: &Arc<Daemon>,
    session: Option<String>,
    repos: &[RepoId],
) -> Result<Defaults, RpcError> {
    let home = daemon.config().home.clone();
    let repos = repos.to_vec();
    let read = move || {
        let named = |repo: RepoId| {
            let settings = repo_settings::read(&home, &repo)
                .inspect_err(|error| tracing::warn!(?error, "can't read a repo's default loop"));
            let name = settings.ok().and_then(|(_, values)| name_in(&values));
            (repo, name)
        };
        repos.into_iter().map(named).collect()
    };
    let repos = tokio::task::spawn_blocking(read)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?;
    Ok(Defaults {
        session,
        repos,
        you: name_in(&daemon.settings().values),
    })
}

fn name_in(settings: &Value) -> Option<String> {
    settings[DEFAULT_LOOP].as_str().map(str::to_string)
}
