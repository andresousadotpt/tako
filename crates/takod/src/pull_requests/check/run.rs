use std::path::PathBuf;
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::ArmId;
use tako_protocol::types::SessionId;
use tokio::sync::oneshot;

use super::answer::{self, Answer};
use super::prompt::{self, ChangedRepo, ChangedText};
use super::reader::{self, Read};
use super::{CheckedFiles, SavedCheck};
use crate::arm_methods::{self, Placement};
use crate::arms::other_folder::OtherFolder;
use crate::arms::place::Place;
use crate::arms::runner::ArmSpec;
use crate::arms::workplace::Workplace;
use crate::daemon::Daemon;
use crate::diff_methods;
use crate::model_settings;
use crate::pull_requests::draft::{self, RepoRead};
use crate::pull_requests::send;
use crate::sessions::file::SessionFile;
use crate::worktrees::live::Target;

pub struct Job {
    pub spec: ArmSpec,
    pub files: Vec<CheckedFiles>,
    pub summary: String,
    pub targets: Vec<Target>,
}

pub async fn spec(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    repos: &[RepoRead],
) -> Result<ArmSpec, RpcError> {
    let no_arm = || RpcError::not_found("arm", &file.session.0);
    let first_arm = file.arms.first().ok_or_else(no_arm)?;
    let agent = &first_arm.agent;
    let worktrees = repos.iter().map(|repo| &repo.target.worktree);
    let first = worktrees.clone().next().ok_or_else(no_arm)?;
    let record = file.arms.iter().find(|arm| arm.works_in(first));
    let (record, worktree) = record
        .and_then(|record| Some((record, record.worktree()?.clone())))
        .ok_or_else(no_arm)?;
    let model = model_settings::for_arm(
        agent,
        None,
        file.model.clone(),
        model_settings::your_default(daemon),
        |agent| daemon.agents().shown_name(agent),
    )
    .unwrap_or_else(|_| first_arm.model.clone());
    let placement = Placement {
        repo: record.repo.clone(),
        workplace: Workplace::Join(Place::from(worktree)),
        other_folders: worktrees.skip(1).cloned().map(OtherFolder::Repo).collect(),
    };
    let plan = arm_methods::plan(daemon, agent).await?;
    let id = ArmId(format!("summary-check-{}", file.session.0));
    let spec = arm_methods::arm_spec(daemon, file, &id, agent, placement, plan, model);
    Ok(ArmSpec {
        mode: PermissionMode::ReadOnly,
        ..spec
    })
}

pub async fn run(
    daemon: Arc<Daemon>,
    session: SessionId,
    run: u64,
    job: Job,
    stopped: oneshot::Receiver<()>,
) {
    daemon.pull_requests_changed(&daemon.pull_requests().last_told(&session));
    let checked = match check(&daemon, job, stopped).await {
        Ok(None) => return,
        Ok(Some(checked)) => Some(checked),
        Err(reason) => {
            let reason = tako_redact::redact(&reason, &daemon.secret_values());
            tracing::warn!(reason, %session, "the summary check gave no result");
            None
        }
    };
    daemon.pull_requests().end_check(&session, run, checked);
    send::tell_apps(&daemon, &session).await;
}

async fn check(
    daemon: &Arc<Daemon>,
    job: Job,
    mut stopped: oneshot::Receiver<()>,
) -> Result<Option<SavedCheck>, String> {
    let known_values = daemon.secret_values();
    let repos = tokio::select! {
        _ = &mut stopped => return Ok(None),
        repos = changed_repos(daemon, &job.targets) => repos.map_err(|error| error.message)?,
    };
    let marker = marker().map_err(|error| error.to_string())?;
    let prompt = prompt::prompt(&job.summary, &repos, &marker, &known_values);
    let text = match reader::ask(daemon, job.spec, &prompt, stopped).await {
        Read::Answered(text) => text,
        Read::Failed(reason) => return Err(reason),
        Read::Stopped => return Ok(None),
    };
    let Answer {
        findings,
        order,
        reason,
    } = answer::parse(&text, &job.summary, repos.len(), &known_values)
        .ok_or("the answer isn't the JSON tako asked for")?;
    let worktree = |place: usize| -> PathBuf { job.targets[place].worktree.clone() };
    Ok(Some(SavedCheck {
        summary: job.summary,
        files: job.files,
        findings,
        order: order.into_iter().map(worktree).collect(),
        order_reason: reason,
    }))
}

async fn changed_repos(
    daemon: &Arc<Daemon>,
    targets: &[Target],
) -> Result<Vec<ChangedRepo>, RpcError> {
    let mut repos = Vec::new();
    for target in targets {
        repos.push(changed_repo(daemon, target).await?);
    }
    Ok(repos)
}

async fn changed_repo(daemon: &Arc<Daemon>, target: &Target) -> Result<ChangedRepo, RpcError> {
    let worktree = draft::read_worktree(daemon, target).await?;
    let mut files = Vec::new();
    let mut length = 0;
    for file in &worktree.files {
        let mut text = ChangedText {
            path: file.path.clone(),
            added: file.added,
            removed: file.removed,
            patch: None,
            no_text: None,
        };
        if length <= prompt::MAX_DIFF {
            let diff = diff_methods::of_file(daemon, target.clone(), file.path.clone()).await?;
            text = text.with(diff);
            length += text.patch.as_ref().map_or(0, String::len);
        }
        files.push(text);
    }
    Ok(ChangedRepo {
        name: target.repo.0.clone(),
        worktree: target.worktree.clone(),
        files,
        more_files: worktree.more_files,
    })
}

fn marker() -> Result<String, getrandom::Error> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
