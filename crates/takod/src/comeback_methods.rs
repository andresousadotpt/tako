use std::path::Path;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::arm::{ArmId, ArmPromptParams, WORKTREE};
use tako_protocol::code;
use tako_protocol::trust::ArmConfig;
use tako_protocol::types::{Empty, NotFoundData};
use tokio::sync::oneshot;

use crate::arm_methods::{self, Placement};
use crate::arms::failure::{Failing, Failure};
use crate::arms::place::Place;
use crate::arms::runner;
use crate::arms::workplace::{OldAgentSession, Workplace};
use crate::arms::{self, Command, StopKind};
use crate::attach_methods::arm_record;
use crate::bots;
use crate::daemon::Daemon;
use crate::daemon::arm_records::{Claim, Wanted};
use crate::params::field;
use crate::scratch;
use crate::session_methods::{Identified, identify_folders_of};
use crate::sessions::check_folders;
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::worktrees::{self, NewWorktree, Worktree};

pub enum Revived {
    Now(Option<Value>),
    Taken,
}

pub async fn start_again(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let arm: ArmId = field(params.as_ref(), "arm")?;
    daemon.arms().until_saved(&arm).await;
    let is_running = daemon.arms().is_running(&arm);
    if is_running && daemon.trust().arm_config(&arm) != ArmConfig::OnAtNextStart {
        daemon.arms().try_again(&arm);
        return Ok(Empty {});
    }
    daemon.refuse_new_work()?;
    if is_running {
        restart(&daemon, &arm).await?;
    } else {
        revive_from_file(&daemon, &arm, None).await?;
    }
    Ok(Empty {})
}

pub async fn stop_to_restart(daemon: &Daemon, arm: &ArmId) -> Result<(), RpcError> {
    let (done, stopped) = oneshot::channel();
    daemon
        .arms()
        .send(arm, Command::Stop(StopKind::Restart, done))?;
    let _ = stopped.await;
    Ok(())
}

async fn restart(daemon: &Arc<Daemon>, arm: &ArmId) -> Result<(), RpcError> {
    stop_to_restart(daemon, arm).await?;
    start_stopped(daemon, arm).await
}

pub async fn start_stopped(daemon: &Arc<Daemon>, arm: &ArmId) -> Result<(), RpcError> {
    let (file, record) = arm_record(daemon, arm)?;
    if let Err(error) = start_once_more(daemon, &file, &record).await {
        didnt_come_back(daemon, &record, error);
    }
    Ok(())
}

async fn start_once_more(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    record: &ArmRecord,
) -> Result<Revived, RpcError> {
    let coming_back = ComingBack {
        file,
        record,
        identified: &identify_folders_of(daemon, file).await?,
        new_prompt: None,
        restarts: true,
    };
    revive(daemon, &coming_back).await
}

fn didnt_come_back(daemon: &Arc<Daemon>, record: &ArmRecord, error: RpcError) {
    let failing = Failing {
        arm: &record.arm,
        agent: &record.agent,
        shown_name: &daemon.agents().shown_name(&record.agent),
        process: None,
    };
    failing.arm_didnt_come_back(daemon, &Failure::from(error));
}

pub async fn prompt_an_ended_arm(
    daemon: &Arc<Daemon>,
    params: &ArmPromptParams,
) -> Result<Revived, RpcError> {
    if is_live(daemon, &params.arm) {
        return Ok(Revived::Taken);
    }
    revive_from_file(daemon, &params.arm, Some(&params.prompt)).await
}

pub async fn bring_back(daemon: &Arc<Daemon>, arm: &ArmId) {
    if is_live(daemon, arm) {
        return;
    }
    let Ok((file, record)) = arm_record(daemon, arm) else {
        return;
    };
    if !file.is_yours()
        || file.saving.is_some()
        || !record.can_come_back()
        || record.failure.is_some()
    {
        return;
    }
    match identify_folders_of(daemon, &file).await {
        Ok(identified) => restore_arm(daemon, &file, &record, &identified).await,
        Err(error) => didnt_come_back(daemon, &record, error),
    }
}

pub async fn restore_queued_arms(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    identified: &Identified,
) {
    let queued = file.arms.iter().filter(|record| {
        record.can_come_back()
            && record.failure.is_none()
            && !record.queue.is_empty()
            && !is_live(daemon, &record.arm)
    });
    for record in queued {
        restore_arm(daemon, file, record, identified).await;
    }
}

fn is_live(daemon: &Daemon, arm: &ArmId) -> bool {
    daemon.arms().is_running(arm) || daemon.arms().is_attached(arm)
}

async fn restore_arm(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    record: &ArmRecord,
    identified: &Identified,
) {
    let coming_back = ComingBack {
        file,
        record,
        identified,
        new_prompt: None,
        restarts: false,
    };
    if let Err(error) = revive(daemon, &coming_back).await {
        didnt_come_back(daemon, record, error);
    }
}

struct ComingBack<'a> {
    file: &'a SessionFile,
    record: &'a ArmRecord,
    identified: &'a Identified,
    new_prompt: Option<&'a str>,
    restarts: bool,
}

async fn revive(daemon: &Arc<Daemon>, coming_back: &ComingBack<'_>) -> Result<Revived, RpcError> {
    bots::run::refuse_outside_a_run(daemon, coming_back.file)?;
    let record = coming_back.record;
    let may_be_new = coming_back.restarts || record.failure.is_some();
    let agent_session = old_agent_session(record, may_be_new)?;
    scratch::require(&daemon.config().home, coming_back.file)?;
    let way_in = way_in(daemon, coming_back)?;
    let plan = arm_methods::plan_or_fetch(daemon, &record.agent).await?;
    let wanted = Wanted {
        record,
        new_prompt: coming_back.new_prompt,
    };
    let won = match daemon.claim_arm(&wanted)? {
        Claim::Won(won) => *won,
        Claim::Taken => return Ok(Revived::Taken),
    };
    let workplace = match way_in {
        WayIn::Kept(place) => Workplace::Restore {
            place,
            agent_session,
            context: won.record.context.clone(),
            knowledge: won.record.knowledge.clone(),
        },
        WayIn::First(place) => Workplace::Join(place),
        WayIn::New(new) => Workplace::Create(new),
    };
    let repo = won.record.repo.clone();
    let own = won.file.folder_of(&repo).unwrap_or(Path::new(""));
    let placement = Placement {
        other_folders: arm_methods::other_folders(coming_back.identified, &repo, own),
        repo,
        workplace,
    };
    let spec = arm_methods::arm_spec(
        daemon,
        &won.file,
        &won.record.arm,
        &won.record.agent,
        placement,
        plan,
        won.record.model.clone(),
    )
    .keeping_to(won.record.limits.clone())
    .with_rules(won.record.rules.clone());
    tokio::spawn(runner::run(Arc::clone(daemon), spec, won.commands));
    Ok(Revived::Now(won.shown_prompt))
}

async fn revive_from_file(
    daemon: &Arc<Daemon>,
    arm: &ArmId,
    new_prompt: Option<&str>,
) -> Result<Revived, RpcError> {
    let (file, record) = arm_record(daemon, arm)?;
    let identified = identify_folders_of(daemon, &file).await?;
    let coming_back = ComingBack {
        file: &file,
        record: &record,
        identified: &identified,
        new_prompt,
        restarts: false,
    };
    revive(daemon, &coming_back).await
}

fn old_agent_session(record: &ArmRecord, may_be_new: bool) -> Result<OldAgentSession, RpcError> {
    match OldAgentSession::of_arm(record, may_be_new) {
        OldAgentSession::None if !may_be_new => Err(arms::arm_not_found(&record.arm)),
        old => Ok(old),
    }
}

enum WayIn {
    Kept(Place),
    First(Place),
    New(NewWorktree),
}

fn way_in(daemon: &Daemon, coming_back: &ComingBack<'_>) -> Result<WayIn, RpcError> {
    let record = coming_back.record;
    if record.place.is_none() {
        return first_way_in(daemon, coming_back);
    }
    if record.merged_at.is_some() {
        make_empty_folder(&worktree_of(record)?.worktree)?;
    }
    let place = place_of(record)?;
    match place {
        Place::Worktree(worktree) => refuse_a_missing_worktree(&worktree.worktree)?,
        Place::YourFolder { your_folder } => check_folders(std::slice::from_ref(your_folder))?,
    }
    Ok(WayIn::Kept(place.clone()))
}

fn make_empty_folder(worktree: &Path) -> Result<(), RpcError> {
    worktrees::make_folder(worktree)
        .map_err(|error| RpcError::internal(format!("Can't open the arm again: {error}")))
}

fn first_way_in(daemon: &Daemon, coming_back: &ComingBack<'_>) -> Result<WayIn, RpcError> {
    let ComingBack {
        file,
        record,
        identified,
        ..
    } = coming_back;
    let folder = file
        .folder_of(&record.repo)
        .ok_or_else(|| RpcError::not_found("repo", &record.repo.0))?;
    if let Some(place) = arm_methods::your_folder(identified, &record.repo, folder) {
        return Ok(WayIn::First(place));
    }
    let worktree = NewWorktree::for_arm(
        &daemon.config().home,
        folder,
        &record.repo,
        &file.session,
        &record.arm,
    );
    Ok(WayIn::New(worktree.on_the_branch_of(file.bot.as_ref())))
}

pub fn worktree_on_disk(record: &ArmRecord) -> Result<&Worktree, RpcError> {
    let worktree = worktree_of(record)?;
    refuse_a_missing_worktree(&worktree.worktree)?;
    Ok(worktree)
}

pub fn worktree_of(record: &ArmRecord) -> Result<&Worktree, RpcError> {
    record.worktree().ok_or_else(|| no_worktree(&record.arm))
}

pub fn place_of(record: &ArmRecord) -> Result<&Place, RpcError> {
    record
        .place
        .as_ref()
        .ok_or_else(|| no_worktree(&record.arm))
}

pub fn no_worktree(arm: &ArmId) -> RpcError {
    let missing = NotFoundData {
        kind: WORKTREE.to_string(),
        id: arm.to_string(),
    };
    RpcError::new(code::NOT_FOUND, format!("{arm} has no worktree.")).with_data(missing)
}

fn refuse_a_missing_worktree(worktree: &Path) -> Result<(), RpcError> {
    if worktree.is_dir() {
        return Ok(());
    }
    let missing = NotFoundData {
        kind: WORKTREE.to_string(),
        id: worktree.display().to_string(),
    };
    Err(RpcError::new(code::NOT_FOUND, "The worktree is gone.").with_data(missing))
}
