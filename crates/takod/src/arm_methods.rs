use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tako_protocol::agent::{AgentState, PermissionMode};
use tako_protocol::arm::{
    AgentNotReadyData, ArmHistoryResult, ArmId, ArmParams, ArmPromptParams, ArmStartParams,
    ArmStartResult, ArmUpdate, SessionStopParams, SessionStopResult,
};
use tako_protocol::model::ModelSource;
use tako_protocol::permission::{
    PermissionAnswerParams, PermissionListParams, PermissionListResult,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::Empty;
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, method};
use tokio::sync::oneshot;
use tokio::time::timeout;

use crate::agent_methods;
use crate::agents::delivery;
use crate::agents::env::AgentEnv;
use crate::agents::start::{NotReady, StartPlan};
use crate::arm_file_methods;
use crate::arms::limits::Limits;
use crate::arms::model::{EffortChoice, ModelPlan};
use crate::arms::other_folder::OtherFolder;
use crate::arms::place::Place;
use crate::arms::runner::{self, ArmSpec, BotSpec};
use crate::arms::workplace::Workplace;
use crate::arms::{self, Command, StopKind};
use crate::attach_methods;
use crate::bots;
use crate::comeback_methods::{self, Revived, place_of};
use crate::daemon::Daemon;
use crate::definitions::arm::Arm;
use crate::loops;
use crate::loops::start::Started;
use crate::model_settings::{self, Levels, Resolved};
use crate::params::field;
use crate::pull_requests::go_on;
use crate::scratch;
use crate::session_methods::{Identified, identify_folders_of};
use crate::sessions::file::SessionFile;
use crate::worktrees::NewWorktree;

pub const STOP_EVERY_ARM_LIMIT: Duration = Duration::from_secs(10);

pub struct Placement {
    pub repo: RepoId,
    pub workplace: Workplace,
    pub other_folders: Vec<OtherFolder>,
}

pub struct Joined {
    pub place: Place,
    pub other_folders: Vec<OtherFolder>,
}

pub struct NewArm {
    pub session: SessionId,
    pub repo: Option<RepoId>,
    pub agent: String,
    pub worktree_of: Option<ArmId>,
    pub joins: Option<Joined>,
    pub definition: Option<Arm>,
    pub models: Levels,
    pub rules: Option<String>,
}

struct Target {
    repo: RepoId,
    folder: PathBuf,
    joins: Option<Place>,
    other_folders: Vec<OtherFolder>,
}

pub async fn start(daemon: Arc<Daemon>, params: Option<Value>) -> Result<ArmStartResult, RpcError> {
    let params = ArmStartParams {
        session: field(params.as_ref(), "session")?,
        repo: field(params.as_ref(), "repo")?,
        agent: field(params.as_ref(), "agent")?,
        prompt: field(params.as_ref(), "prompt")?,
        worktree_of: field(params.as_ref(), "worktree_of")?,
        model: field(params.as_ref(), "model")?,
        arm_file: field(params.as_ref(), "arm_file")?,
        open_file: field(params.as_ref(), "open_file")?,
        learn: field(params.as_ref(), "learn")?,
    };
    daemon.refuse_new_work()?;
    let prompt = match loops::start::start(&daemon, &params).await? {
        Started::Loop(arm) => return Ok(ArmStartResult { arm }),
        Started::NoLoop { prompt } => prompt,
    };
    let definition = match &params.arm_file {
        Some(name) => {
            let folder = folder_for(&daemon, &params).await?;
            Some(arm_file_methods::arm_for(&daemon, &params.session, &folder, name).await?)
        }
        None => None,
    };
    let new = NewArm {
        models: Levels::default().with(ModelSource::Arm, params.model),
        session: params.session,
        repo: params.repo,
        agent: params.agent,
        worktree_of: params.worktree_of,
        joins: None,
        definition,
        rules: None,
    };
    let arm = start_arm(&daemon, new, |_| prompt).await?;
    Ok(ArmStartResult { arm })
}

async fn folder_for(daemon: &Arc<Daemon>, params: &ArmStartParams) -> Result<PathBuf, RpcError> {
    let found = find_target(
        daemon,
        &params.session,
        params.repo.as_ref(),
        params.worktree_of.as_ref(),
    )
    .await?;
    Ok(found.folder)
}

async fn find_target(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    repo: Option<&RepoId>,
    worktree_of: Option<&ArmId>,
) -> Result<Target, RpcError> {
    let file = daemon.session_file(session)?;
    let identified = identify_folders_of(daemon, &file).await?;
    daemon.add_repos(session, &identified.repos);
    let file = daemon.session_file(session)?;
    let scratch = scratch::own_folder(&daemon.config().home, &file);
    target(&file, repo, worktree_of, &identified, scratch.as_deref())
}

pub async fn start_arm(
    daemon: &Arc<Daemon>,
    new: NewArm,
    write_prompt: impl FnOnce(&ArmId) -> String,
) -> Result<ArmId, RpcError> {
    if let Some(other) = &new.worktree_of {
        go_on::after_a_merge(daemon, other).await?;
    }
    let mut target = find_target(
        daemon,
        &new.session,
        new.repo.as_ref(),
        new.worktree_of.as_ref(),
    )
    .await?;
    if let Some(joined) = new.joins {
        target.joins = Some(joined.place);
        target.other_folders = joined.other_folders;
    }
    let file = daemon.session_file(&new.session)?;
    let own_model = new.definition.as_ref().and_then(|arm| arm.model.clone());
    let models = new
        .models
        .or(ModelSource::Arm, own_model)
        .with_session(daemon, &file);
    let model = model_settings::for_arm(&new.agent, models, |agent| {
        daemon.agents().shown_name(agent)
    })?;
    let plan = plan_or_fetch(daemon, &new.agent).await?;
    daemon.session_file(&new.session)?.refuse_during_a_save()?;
    bots::run::refuse_outside_a_run(daemon, &file)?;
    let (arm, commands) = daemon.arms().add(&new.session, &target.repo, &new.agent);
    let workplace = match target.joins {
        Some(place) => Workplace::Join(place),
        None => {
            let worktree = NewWorktree::for_arm(
                &daemon.config().home,
                &target.folder,
                &target.repo,
                &new.session,
                &arm,
            );
            Workplace::Create(worktree.on_the_branch_of(file.bot.as_ref()))
        }
    };
    let placement = Placement {
        repo: target.repo,
        workplace,
        other_folders: target.other_folders,
    };
    let spec = arm_spec(daemon, &file, &arm, &new.agent, placement, plan, model)
        .keeping_to(new.definition.as_ref().map(Limits::of))
        .with_rules(new.rules);
    let prompt = write_prompt(&arm);
    daemon.keep_first_prompt(&new.session, loops::prompt::your_words(&prompt));
    arms::submit_yours(daemon, &arm, prompt)?;
    daemon.forget_first_message(&new.session);
    tokio::spawn(runner::run(Arc::clone(daemon), spec, commands));
    Ok(arm)
}

fn target(
    file: &SessionFile,
    repo: Option<&RepoId>,
    worktree_of: Option<&ArmId>,
    identified: &Identified,
    scratch: Option<&Path>,
) -> Result<Target, RpcError> {
    let (repo, joins) = match worktree_of {
        Some(other) => {
            let record = file
                .arm(other)
                .ok_or_else(|| RpcError::not_found("arm", &other.0))?;
            (record.repo.clone(), Some(place_of(record)?.clone()))
        }
        None => (chosen_repo(file, repo, identified, scratch)?, None),
    };
    let folder = file
        .folder_of(&repo)
        .map(PathBuf::from)
        .ok_or_else(|| RpcError::invalid_params("repo"))?;
    let joins = joins.or_else(|| your_folder(identified, &repo, &folder));
    Ok(Target {
        other_folders: other_folders(identified, &repo, &folder),
        repo,
        folder,
        joins,
    })
}

pub fn your_folder(identified: &Identified, repo: &RepoId, folder: &Path) -> Option<Place> {
    let started_with_no_commit = repo.is_a_folder();
    (started_with_no_commit || identified.is_plain(folder)).then(|| Place::YourFolder {
        your_folder: folder.to_path_buf(),
    })
}

fn chosen_repo(
    file: &SessionFile,
    asked: Option<&RepoId>,
    identified: &Identified,
    scratch: Option<&Path>,
) -> Result<RepoId, RpcError> {
    let before_its_first_commit = asked.filter(|repo| repo.is_a_folder());
    let folder = before_its_first_commit.and_then(|repo| file.folder_of(repo));
    let asked = folder
        .and_then(|folder| identified.repo_of(folder))
        .or(asked);
    let found = match asked {
        Some(asked) => identified
            .repos
            .iter()
            .find_map(|(_, repo)| repo.as_ref().filter(|repo| *repo == asked)),
        None => first_of_yours(identified, scratch).and_then(|(_, repo)| repo.as_ref()),
    };
    found.cloned().ok_or_else(|| {
        identified
            .why_git_doesnt_run()
            .unwrap_or_else(|| RpcError::invalid_params("repo"))
    })
}

fn first_of_yours<'a>(
    identified: &'a Identified,
    scratch: Option<&Path>,
) -> Option<&'a (PathBuf, Option<RepoId>)> {
    let mut all = identified.repos.iter();
    let yours = all.find(|(folder, _)| Some(folder.as_path()) != scratch);
    yours.or_else(|| identified.repos.first())
}

pub fn other_folders(identified: &Identified, repo: &RepoId, own: &Path) -> Vec<OtherFolder> {
    let mut others = Vec::new();
    for (folder, its_repo) in identified.repos.iter().filter(|(folder, _)| folder != own) {
        match its_repo {
            None => {
                tracing::warn!(folder = %folder.display(), "tako can't identify a folder, so no agent gets it");
            }
            Some(its_repo) if its_repo == repo => {}
            Some(_) if identified.is_plain(folder) => {
                others.push(OtherFolder::Plain(folder.clone()))
            }
            Some(_) => others.push(OtherFolder::Repo(folder.clone())),
        }
    }
    others
}

pub fn arm_spec(
    daemon: &Daemon,
    file: &SessionFile,
    arm: &ArmId,
    agent: &str,
    placement: Placement,
    plan: impl Into<Option<StartPlan>>,
    model: Option<Resolved>,
) -> ArmSpec {
    let spec = read_only_spec(daemon, &file.session, arm, agent, placement, plan, model);
    ArmSpec {
        mode: file.mode,
        bot: file.bot.as_ref().map(BotSpec::of),
        ..spec
    }
}

pub fn read_only_spec(
    daemon: &Daemon,
    session: &SessionId,
    arm: &ArmId,
    agent: &str,
    placement: Placement,
    plan: impl Into<Option<StartPlan>>,
    model: Option<Resolved>,
) -> ArmSpec {
    let profile = daemon.agents().profile(agent);
    ArmSpec {
        arm: arm.clone(),
        session: session.clone(),
        agent: agent.to_string(),
        shown_name: daemon.agents().shown_name(agent),
        repo: placement.repo,
        workplace: placement.workplace,
        other_folders: placement.other_folders,
        mode: PermissionMode::ReadOnly,
        modes: daemon.agents().modes(agent),
        requests: profile
            .as_ref()
            .and_then(|profile| profile.requests.clone()),
        deny: profile.and_then(|profile| profile.deny),
        limits: None,
        rules: None,
        bot: None,
        model: ModelPlan {
            resolved: model,
            profile_models: daemon.agents().models(agent),
            known_names: daemon.agents().model_names(agent),
            effort: EffortChoice::default(),
        },
        plan: plan.into(),
        temp: daemon.config().arm_temp.join(&arm.0),
    }
}

pub async fn plan(daemon: &Arc<Daemon>, agent: &str) -> Result<StartPlan, RpcError> {
    try_to_plan(daemon, agent)
        .await?
        .map_err(|not_ready| refuse(agent, not_ready))
}

pub async fn plan_or_fetch(
    daemon: &Arc<Daemon>,
    agent: &str,
) -> Result<Option<StartPlan>, RpcError> {
    match try_to_plan(daemon, agent).await? {
        Ok(plan) => Ok(Some(plan)),
        Err(not_ready) if not_ready.state == AgentState::NeedsFetch => Ok(None),
        Err(not_ready) => Err(refuse(agent, not_ready)),
    }
}

fn refuse(agent: &str, not_ready: NotReady) -> RpcError {
    RpcError::agent_not_ready(AgentNotReadyData {
        agent: agent.to_string(),
        state: not_ready.state,
        reason: not_ready.reason,
    })
}

async fn try_to_plan(
    daemon: &Arc<Daemon>,
    agent: &str,
) -> Result<Result<StartPlan, NotReady>, RpcError> {
    let env = daemon.agents().env().await;
    let planned = match plan_with(daemon, agent, env).await? {
        Err(not_ready) if not_ready.lacks_a_program() => {
            let env = agent_methods::read_your_path_in_a_call(daemon).await;
            plan_with(daemon, agent, env).await?
        }
        planned => planned,
    };
    Ok(planned.map(|plan| with_own_sandbox(daemon, agent, plan)))
}

async fn plan_with(
    daemon: &Arc<Daemon>,
    agent: &str,
    env: AgentEnv,
) -> Result<Result<StartPlan, NotReady>, RpcError> {
    let planner = Arc::clone(daemon);
    let name = agent.to_string();
    tokio::task::spawn_blocking(move || planner.agents().start_plan(&name, &env))
        .await
        .map_err(|error| RpcError::internal(error.to_string()))
}

pub fn with_own_sandbox(daemon: &Daemon, agent: &str, plan: StartPlan) -> StartPlan {
    let on = daemon
        .agents()
        .profile(agent)
        .and_then(|profile| profile.sandbox)
        .and_then(|sandbox| sandbox.on);
    match on {
        Some(on) => delivery::apply(plan, &on),
        None => plan,
    }
}

pub async fn prompt(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = ArmPromptParams {
        arm: field(params.as_ref(), "arm")?,
        prompt: field(params.as_ref(), "prompt")?,
    };
    send_yours(&daemon, params).await?;
    Ok(Empty {})
}

pub async fn send_yours(daemon: &Arc<Daemon>, params: ArmPromptParams) -> Result<(), RpcError> {
    daemon.arms().until_saved(&params.arm).await;
    let new_worktree = go_on::after_a_merge(daemon, &params.arm).await?;
    let update = match comeback_methods::prompt_an_ended_arm(daemon, &params).await? {
        Revived::Now(Some(shown)) => shown,
        Revived::Now(None) | Revived::Taken => {
            arms::submit_yours(daemon, &params.arm, params.prompt)?
        }
    };
    let new_worktree = new_worktree.map(|new| new.to_update());
    if let Some(line) = &new_worktree {
        daemon.arms().record(&params.arm, line);
    }
    for update in [update].into_iter().chain(new_worktree) {
        let update = ArmUpdate {
            arm: params.arm.clone(),
            update,
        };
        daemon.notify_apps(method::ARM_UPDATE, update);
    }
    Ok(())
}

pub fn cancel(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = ArmParams {
        arm: field(params, "arm")?,
    };
    daemon.arms().send(&params.arm, Command::Cancel)?;
    Ok(Empty {})
}

pub async fn history(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<ArmHistoryResult, RpcError> {
    let params = ArmParams {
        arm: field(params.as_ref(), "arm")?,
    };
    comeback_methods::bring_back(&daemon, &params.arm).await;
    let known = match daemon.arms().history(&params.arm) {
        Ok(updates) => Ok(bots::run::without_takos_messages(
            &daemon,
            &params.arm,
            updates,
        )),
        Err(error) => bots::run::thread_from_before(&daemon, &params.arm)
            .await
            .ok_or(error),
    };
    match known {
        Ok(updates) => Ok(ArmHistoryResult {
            updates,
            lost: false,
        }),
        Err(_) if has_failed(&daemon, &params.arm) => Ok(ArmHistoryResult {
            updates: Vec::new(),
            lost: true,
        }),
        Err(error) => Err(error),
    }
}

fn has_failed(daemon: &Daemon, arm: &ArmId) -> bool {
    attach_methods::arm_record(daemon, arm).is_ok_and(|(_, record)| record.failure.is_some())
}

pub async fn stop(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = ArmParams {
        arm: field(params.as_ref(), "arm")?,
    };
    match stop_arm(&daemon, &params.arm, StopKind::Arm).await {
        Err(error) if !daemon.stop_failed_arm(&params.arm) => Err(error),
        Ok(()) | Err(_) => Ok(Empty {}),
    }
}

async fn stop_arm(daemon: &Daemon, arm: &ArmId, kind: StopKind) -> Result<(), RpcError> {
    let (done, stopped) = oneshot::channel();
    daemon.arms().send(arm, Command::Stop(kind, done))?;
    let _ = stopped.await;
    Ok(())
}

pub async fn stop_session(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<SessionStopResult, RpcError> {
    let params = SessionStopParams {
        session: field(params.as_ref(), "session")?,
    };
    daemon.session_folders(&params.session)?;
    let arms = stop_arms_of(&daemon, &params.session).await;
    Ok(SessionStopResult { arms })
}

pub async fn stop_arms_of(daemon: &Daemon, session: &SessionId) -> Vec<ArmId> {
    daemon.change_run(session, |run| run.waiting.clear());
    let arms = daemon.arms().of_session(session);
    stop_all_of(daemon, &arms, StopKind::Arm).await;
    arms
}

pub async fn stop_every_arm(daemon: &Daemon) {
    let arms = daemon.arms().all();
    let _ = timeout(
        STOP_EVERY_ARM_LIMIT,
        stop_all_of(daemon, &arms, StopKind::Quit),
    )
    .await;
}

pub async fn end_arms_of_a_bot(daemon: &Daemon, run: &SessionId) {
    let arms = daemon.arms().of_session(run);
    stop_all_of(daemon, &arms, StopKind::BotRunEnds).await;
}

pub async fn stop_arms(daemon: &Daemon, arms: &[ArmId]) {
    stop_all_of(daemon, arms, StopKind::Arm).await;
}

async fn stop_all_of(daemon: &Daemon, arms: &[ArmId], kind: StopKind) {
    let stops = arms.iter().map(|arm| stop_arm(daemon, arm, kind));
    futures::future::join_all(stops).await;
}

pub fn answer_permission(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = PermissionAnswerParams {
        permission: field(params, "permission")?,
        option: field(params, "option")?,
    };
    let closed = daemon
        .arms()
        .answer_permission(&params.permission, &params.option)?;
    daemon.notify_permission_closed(closed);
    Ok(Empty {})
}

pub fn list_permissions(
    daemon: &Daemon,
    params: Option<&Value>,
) -> Result<PermissionListResult, RpcError> {
    let params = PermissionListParams {
        session: field(params, "session")?,
    };
    if let Some(session) = &params.session {
        daemon.session_folders(session)?;
    }
    Ok(PermissionListResult {
        permissions: daemon.arms().list_permissions(params.session.as_ref()),
    })
}

#[cfg(test)]
mod tests {
    use tako_protocol::agent::PermissionMode;

    use super::*;
    use crate::git::test_repo::TestRepo;

    #[test]
    fn an_agent_gets_only_folders_that_tako_can_identify() {
        let home = tempfile::tempdir().unwrap();
        let (repo, plain) = (TestRepo::with_a_commit(), tempfile::tempdir().unwrap());
        let folders = vec![repo.path().to_path_buf(), plain.path().to_path_buf()];
        let others = |git: &Path| {
            let identified = Identified::of(git, home.path(), folders.clone());
            let repo = RepoId("example.com/acme/api".to_string());
            other_folders(&identified, &repo, Path::new("/acme/api"))
        };
        assert_eq!(
            others(&tako_testkit::git_with_no_settings()),
            [
                OtherFolder::Repo(folders[0].clone()),
                OtherFolder::Plain(folders[1].clone()),
            ]
        );
        assert!(others(Path::new("/no/such/git")).is_empty());
    }

    #[test]
    fn a_folder_that_became_a_repo_is_no_other_folder_and_its_old_id_still_finds_it() {
        let home = tempfile::tempdir().unwrap();
        let repo = TestRepo::with_a_commit();
        let folder = repo.path().to_path_buf();
        let git = tako_testkit::git_with_no_settings();
        let identified = Identified::of(&git, home.path(), vec![folder.clone()]);
        let old = crate::folder_id::of(&folder).unwrap();
        let mut file = SessionFile::new(
            SessionId("course".to_string()),
            PermissionMode::Ask,
            vec![folder.clone()],
        );
        file.add_repos(&[(folder.clone(), Some(old.clone()))]);
        file.add_repos(&identified.repos);
        assert!(other_folders(&identified, &old, &folder).is_empty());
        let chosen = chosen_repo(&file, Some(&old), &identified, None).unwrap();
        assert_eq!(Some(&chosen), identified.repo_of(&folder));
        assert!(your_folder(&identified, &chosen, &folder).is_none());
    }

    #[test]
    fn a_new_arm_works_in_the_folder_you_added_and_uses_the_scratch_folder_too() {
        let home = tempfile::tempdir().unwrap();
        let repo = TestRepo::with_a_commit();
        let session = SessionId("session".to_string());
        let scratch = scratch::make(home.path(), &session).unwrap();
        let git = tako_testkit::git_with_no_settings();
        let chosen_in = |folders: &[&Path]| {
            let folders: Vec<PathBuf> = folders.iter().map(|one| one.to_path_buf()).collect();
            let identified = Identified::of(&git, home.path(), folders.clone());
            let file = SessionFile::new(session.clone(), PermissionMode::Ask, folders);
            let chosen = chosen_repo(&file, None, &identified, Some(&scratch)).unwrap();
            let own = identified
                .repos
                .iter()
                .find(|(_, one)| *one == Some(chosen.clone()));
            let own = own.unwrap().0.clone();
            let others = other_folders(&identified, &chosen, &own);
            (own, others)
        };
        assert_eq!(chosen_in(&[&scratch]), (scratch.clone(), Vec::new()));
        assert_eq!(
            chosen_in(&[&scratch, repo.path()]),
            (
                repo.path().to_path_buf(),
                vec![OtherFolder::Plain(scratch.clone())]
            )
        );
    }
}
