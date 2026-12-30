use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::agent_session::AgentSessionId;
use super::other_folder::OtherFolder;
use super::place::Place;
use super::runner::ArmSpec;
use super::temp;
use crate::daemon::Daemon;
use crate::folder_id;
use crate::git::Git;
use crate::git::arm_repo;
use crate::sessions::file::ArmRecord;
use crate::trust_methods;
use crate::worktrees::{self, NewWorktree, Worktree};

pub enum Workplace {
    Create(NewWorktree),
    Join(Place),
    Restore {
        place: Place,
        agent_session: OldAgentSession,
        context: Option<String>,
        knowledge: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OldAgentSession {
    None,
    Load(AgentSessionId),
    LoadOrReplace(AgentSessionId),
    Replace,
    LeftBehind { thread: String },
}

impl OldAgentSession {
    pub fn of_arm(record: &ArmRecord, has_failed: bool) -> OldAgentSession {
        match &record.old_thread {
            Some(thread) => OldAgentSession::LeftBehind {
                thread: thread.clone(),
            },
            None => OldAgentSession::of(record.agent_session.as_deref(), has_failed),
        }
    }

    fn of(saved: Option<&str>, has_failed: bool) -> OldAgentSession {
        let Some(saved) = saved else {
            return OldAgentSession::None;
        };
        match AgentSessionId::parse(saved) {
            Some(id) if has_failed => OldAgentSession::LoadOrReplace(id),
            Some(id) => OldAgentSession::Load(id),
            None => OldAgentSession::Replace,
        }
    }
}

impl Workplace {
    pub fn folder(&self) -> &Path {
        match self {
            Workplace::Create(new) => &new.worktree,
            Workplace::Join(place) | Workplace::Restore { place, .. } => place.folder(),
        }
    }

    pub fn old_thread(&self) -> Option<&str> {
        match self {
            Workplace::Restore {
                agent_session: OldAgentSession::LeftBehind { thread },
                ..
            } => Some(thread),
            _ => None,
        }
    }

    pub fn your_folder(&self) -> Option<&Path> {
        match self {
            Workplace::Create(_) => None,
            Workplace::Join(place) | Workplace::Restore { place, .. } => place.your_folder(),
        }
    }
}

pub async fn prepare(daemon: &Arc<Daemon>, spec: &ArmSpec) -> Result<Place, String> {
    let place = find_place(daemon, spec).await;
    match &spec.workplace {
        Workplace::Create(_) => keep_in_session(daemon, spec, place.as_ref().ok()),
        Workplace::Join(joined) => keep_in_session(daemon, spec, Some(joined)),
        Workplace::Restore { .. } => {}
    }
    place
}

async fn find_place(daemon: &Arc<Daemon>, spec: &ArmSpec) -> Result<Place, String> {
    temp::create(&spec.temp)
        .map_err(|error| format!("Can't create the arm's temp folder: {error}."))?;
    match &spec.workplace {
        Workplace::Create(new) => make_worktree(daemon, &spec.session, &spec.repo, new).await,
        Workplace::Join(place) | Workplace::Restore { place, .. } => Ok(place.clone()),
    }
}

pub async fn make_worktree(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    repo: &RepoId,
    new: &NewWorktree,
) -> Result<Place, String> {
    let worktree = create_worktree(daemon, new).await?;
    trust_methods::arm::remember_new_worktree(daemon, session, repo, &worktree.worktree).await;
    Ok(Place::from(worktree))
}

pub async fn list_its_folders(
    daemon: &Arc<Daemon>,
    spec: &ArmSpec,
    place: &Place,
) -> Result<(), String> {
    let others = spec.other_folders.iter().filter_map(OtherFolder::plain);
    let folders = place.your_folder().into_iter().chain(others);
    list_before_the_first_arm(daemon, folders.map(Path::to_path_buf).collect()).await
}

pub async fn list_the_plain_ones(daemon: &Arc<Daemon>, spec: &ArmSpec) -> Result<(), String> {
    let others = spec.other_folders.iter().filter_map(OtherFolder::plain);
    let mut folders: Vec<PathBuf> = others.map(Path::to_path_buf).collect();
    if let Some(own) = spec.workplace.your_folder().map(Path::to_path_buf) {
        let (looking, looked_at) = (Arc::clone(daemon), own.clone());
        let identity = tokio::task::spawn_blocking(move || {
            let config = looking.config();
            folder_id::identify(&config.git, &config.home, &looked_at)
        });
        let identity = identity.await.map_err(|error| error.to_string())?;
        let identity = identity
            .ok_or_else(|| format!("tako can't tell which repo {} is in.", own.display()))?;
        folders.extend(identity.is_plain.then_some(own));
    }
    list_before_the_first_arm(daemon, folders).await
}

async fn list_before_the_first_arm(
    daemon: &Arc<Daemon>,
    folders: Vec<PathBuf>,
) -> Result<(), String> {
    let known_repos = daemon.folders_of_known_repos();
    change_the_list(daemon, move |git| {
        arm_repo::list_before_the_first_arm(git, &folders, &known_repos)
    })
    .await
}

pub async fn list_folder(daemon: &Arc<Daemon>, folder: &Path) -> Result<(), String> {
    let folder = folder.to_path_buf();
    change_the_list(daemon, move |git| git.arm_folders().add([folder.as_path()])).await
}

async fn change_the_list(
    daemon: &Daemon,
    change: impl FnOnce(&Git) -> io::Result<()> + Send + 'static,
) -> Result<(), String> {
    let git = daemon.git_without_your_path().clone();
    let file = git.arm_folders().file();
    let changed = tokio::task::spawn_blocking(move || change(&git)).await;
    changed.map_err(io::Error::from).flatten().map_err(|error| {
        format!(
            "tako can't add the folder to {}, its list of the folders where arms work: {error}.",
            file.display()
        )
    })
}

pub async fn list_folders_of_every_session(daemon: &Arc<Daemon>) {
    for folder in daemon.folders_arms_worked_in() {
        if let Err(error) = list_folder(daemon, &folder).await {
            tracing::warn!(%error, "can't list a folder of an older session");
        }
    }
}

async fn create_worktree(daemon: &Daemon, new: &NewWorktree) -> Result<Worktree, String> {
    let git = daemon.git().await;
    let new = new.clone();
    let created = tokio::task::spawn_blocking(move || worktrees::create(&git, &new)).await;
    let message = match created {
        Ok(Ok(worktree)) => return Ok(worktree),
        Ok(Err(error)) => error.to_string(),
        Err(error) => error.to_string(),
    };
    Err(format!("Can't create the worktree: {message}"))
}

fn keep_in_session(daemon: &Daemon, spec: &ArmSpec, place: Option<&Place>) {
    let record = new_record(daemon, spec, place);
    daemon.change_session(&spec.session, |file| match file.arm_mut(&spec.arm) {
        Some(known) => {
            known.place = record.place;
            known.merged_at = None;
        }
        None => file.arms.push(record),
    });
}

fn new_record(daemon: &Daemon, spec: &ArmSpec, place: Option<&Place>) -> ArmRecord {
    ArmRecord {
        arm: spec.arm.clone(),
        agent: spec.agent.clone(),
        agent_session: None,
        old_thread: None,
        repo: spec.repo.clone(),
        place: place.cloned(),
        merged_at: None,
        context: None,
        knowledge: None,
        queue: daemon.arms().queue_of(&spec.arm).unwrap_or_default(),
        model: spec.model.resolved.clone(),
        failure: None,
        attached: None,
        before_cli: None,
        limits: spec.limits.clone(),
        rules: spec.rules.clone(),
    }
}

pub fn remember_agent_session(daemon: &Daemon, arm: &ArmId, session: &AgentSessionId) {
    let id = session.as_str().to_string();
    daemon.change_arm_record(arm, |record| {
        record.agent_session = Some(id);
        record.old_thread = None;
    });
}

pub fn remember_what_it_knows(
    daemon: &Daemon,
    arm: &ArmId,
    context: Option<String>,
    knowledge: Option<String>,
) {
    daemon.change_arm_record(arm, |record| {
        if context.is_some() {
            record.context = context;
        }
        record.knowledge = knowledge;
    });
}

pub fn forget_agent_session(daemon: &Daemon, arm: &ArmId) {
    daemon.change_arm_record(arm, |record| {
        record.agent_session = None;
        record.old_thread = None;
        record.queue.clear();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> AgentSessionId {
        AgentSessionId::parse(text).unwrap()
    }

    #[test]
    fn an_arm_loads_its_agent_session_and_a_failed_one_may_replace_it() {
        let saved = Some("0199a2f4");
        let load = OldAgentSession::Load(id("0199a2f4"));
        assert_eq!(OldAgentSession::of(saved, false), load);
        let load_or_replace = OldAgentSession::LoadOrReplace(id("0199a2f4"));
        assert_eq!(OldAgentSession::of(saved, true), load_or_replace);
        assert_eq!(OldAgentSession::of(None, true), OldAgentSession::None);
    }

    #[test]
    fn an_agent_session_whose_id_breaks_the_rule_is_replaced() {
        for has_failed in [false, true] {
            let old = OldAgentSession::of(Some("not an id"), has_failed);
            assert_eq!(old, OldAgentSession::Replace);
        }
    }
}
