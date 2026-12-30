use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::trust::{ArmConfig, RepoTrust, RepoTrustNotice, TrustState};
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, code, method};

use super::{cant_read, in_background};
use crate::agents::delivery;
use crate::agents::start::StartPlan;
use crate::arms::failure::Failure;
use crate::arms::runner::ArmSpec;
use crate::attach_methods::arm_record;
use crate::comeback_methods::worktree_on_disk;
use crate::daemon::Daemon;
use crate::sessions::file::SessionFile;
use crate::trust::change::Compared;
use crate::trust::files::AgentConfig;
use crate::trust::worktree::{self, ArmPlace, Look};

struct Fit {
    plan: Result<StartPlan, Failure>,
    needs_an_answer: Option<ArmPlace>,
}

pub async fn fit_plan(
    daemon: &Arc<Daemon>,
    spec: &ArmSpec,
    worktree: &Path,
) -> Result<StartPlan, Failure> {
    let fit = fit(daemon, spec, worktree).await?;
    match &fit.needs_an_answer {
        Some(place) => ask(daemon, &spec.arm, place),
        None => set_config(daemon, &spec.arm, ArmConfig::On),
    }
    fit.plan
}

pub async fn fit_plan_quietly(
    daemon: &Arc<Daemon>,
    spec: &ArmSpec,
    worktree: &Path,
) -> Result<StartPlan, Failure> {
    fit(daemon, spec, worktree).await?.plan
}

async fn fit(daemon: &Arc<Daemon>, spec: &ArmSpec, worktree: &Path) -> Result<Fit, Failure> {
    let file = daemon.session_file(&spec.session)?;
    super::check_folders_never_checked(daemon, &file.folders).await;
    if let Some(your_folder) = spec.workplace.your_folder() {
        look_again(daemon, your_folder).await?;
    }
    let not_trusted = daemon.trust().not_trusted(&file.folders);
    let place = place(daemon, &file, &spec.agent, &spec.repo, worktree);
    if not_trusted.contains(&place.folder) {
        let plan = without_repo_config(daemon, spec, &with_worktree(&not_trusted, worktree))
            .ok_or_else(|| cant_skip_the_repos_config(spec, &place.folder));
        return Ok(Fit {
            plan,
            needs_an_answer: None,
        });
    }
    let is_your_folder = spec.workplace.your_folder().is_some();
    if !is_your_folder && !check_and_keep(daemon, &place).await? {
        let plan = without_repo_config(daemon, spec, &with_worktree(&not_trusted, worktree))
            .ok_or_else(|| cant_skip_the_worktrees_config(spec));
        return Ok(Fit {
            plan,
            needs_an_answer: Some(place),
        });
    }
    let plan = match not_trusted.first() {
        None => spec.start_plan(),
        Some(folder) => without_repo_config(daemon, spec, &not_trusted)
            .ok_or_else(|| cant_skip_the_repos_config(spec, folder)),
    };
    Ok(Fit {
        plan,
        needs_an_answer: None,
    })
}

pub async fn refuse_a_changed_worktree(daemon: &Arc<Daemon>, arm: &ArmId) -> Result<(), RpcError> {
    let (_, record) = arm_record(daemon, arm)?;
    let has_no_worktree = worktree_on_disk(&record).is_err();
    if has_no_worktree {
        return Ok(());
    }
    let place = placed(daemon, arm)?;
    if check_and_keep(daemon, &place).await? {
        return Ok(());
    }
    Err(RpcError::worktree_not_trusted(&place.folder, arm))
}

pub async fn look_again(daemon: &Arc<Daemon>, folder: &Path) -> Result<(), RpcError> {
    let (looking, folder) = (Arc::clone(daemon), folder.to_path_buf());
    in_background(move || super::check_now(&looking, &folder)).await
}

fn with_worktree(folders: &[PathBuf], worktree: &Path) -> Vec<PathBuf> {
    let worktree = Some(worktree.to_path_buf()).filter(|worktree| !folders.contains(worktree));
    folders.iter().cloned().chain(worktree).collect()
}

fn ask(daemon: &Daemon, arm: &ArmId, place: &ArmPlace) {
    set_config(daemon, arm, ArmConfig::Off);
    let notice = notice(arm, place, TrustState::Changed);
    daemon.notify_apps(method::REPO_TRUST_ASKED, notice);
}

pub async fn remember_new_worktree(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    repo: &RepoId,
    worktree: &Path,
) {
    let agents = daemon.agents().repo_config();
    let (session, repo) = (session.clone(), repo.clone());
    let worktree = worktree.to_path_buf();
    let changing = Arc::clone(daemon);
    let written = in_background(move || {
        let home = &changing.config().home;
        changing
            .trust()
            .change_records(|| worktree::remember_new(home, &session, &repo, &worktree, &agents))
    });
    if let Ok(Err(error)) = written.await {
        tracing::warn!(%error, "can't write a worktree's trust record");
    }
}

pub async fn get(daemon: &Arc<Daemon>, arm: &ArmId) -> Result<RepoTrust, RpcError> {
    let (place, looked) = look(daemon, arm).await?;
    let home = daemon.config().home.clone();
    let state = looked.state();
    let (reported, reported_in) = (arm.clone(), place.clone());
    let report =
        in_background(move || worktree::report(&home, &reported, &reported_in, &looked)).await?;
    note(daemon, arm, &place, state);
    Ok(report)
}

pub async fn set(daemon: &Arc<Daemon>, arm: &ArmId, digest: String) -> Result<(), RpcError> {
    let place = placed(daemon, arm)?;
    let changing = Arc::clone(daemon);
    let (trusting, trusted_in) = (arm.clone(), place.clone());
    in_background(move || {
        let home = &changing.config().home;
        changing.trust().change_records(|| {
            let looked = worktree::look(home, &trusted_in);
            refuse_a_change(&trusting, &trusted_in, &looked, &digest)?;
            if let Some(file) = looked.snapshot.unreadable() {
                return Err(cant_read(file));
            }
            worktree::trust(home, &trusted_in, &looked).map_err(|error| {
                RpcError::internal(format!("Can't write the trust record: {error}"))
            })
        })
    })
    .await??;
    note(daemon, arm, &place, TrustState::Trusted);
    note_others_in(daemon, arm, &place.worktree).await;
    Ok(())
}

pub async fn with_file<T: Send + 'static>(
    daemon: &Arc<Daemon>,
    arm: &ArmId,
    digest: &str,
    path: String,
    shown: impl FnOnce(Compared, TrustState) -> T + Send + 'static,
) -> Result<T, RpcError> {
    let (place, looked) = look(daemon, arm).await?;
    refuse_a_change(arm, &place, &looked, digest)?;
    let home = daemon.config().home.clone();
    in_background(move || {
        let state = looked.state();
        shown(worktree::compared(&home, &place, &looked, &path), state)
    })
    .await
}

fn refuse_a_change(
    arm: &ArmId,
    place: &ArmPlace,
    looked: &Look,
    digest: &str,
) -> Result<(), RpcError> {
    if looked.snapshot.digest == digest {
        return Ok(());
    }
    Err(RpcError::trust_changed(
        &place.folder,
        Some(arm),
        &looked.snapshot.digest,
    ))
}

async fn note_others_in(daemon: &Arc<Daemon>, trusted: &ArmId, worktree: &Path) {
    let Ok((file, _)) = arm_record(daemon, trusted) else {
        return;
    };
    let others = file.arms.iter().filter(|record| {
        record.arm != *trusted
            && record.works_in(worktree)
            && daemon.trust().arm_config(&record.arm) == ArmConfig::Off
    });
    for other in others {
        if let Ok((place, looked)) = look(daemon, &other.arm).await {
            note(daemon, &other.arm, &place, looked.state());
        }
    }
}

fn note(daemon: &Daemon, arm: &ArmId, place: &ArmPlace, state: TrustState) {
    if state.needs_an_answer() || daemon.trust().arm_config(arm) != ArmConfig::Off {
        return;
    }
    let config = if daemon.arms().is_running(arm) {
        ArmConfig::OnAtNextStart
    } else {
        ArmConfig::On
    };
    set_config(daemon, arm, config);
    daemon.notify_apps(method::REPO_TRUST_CHANGED, notice(arm, place, state));
}

fn set_config(daemon: &Daemon, arm: &ArmId, config: ArmConfig) {
    if daemon.trust().set_arm_config(arm, config) {
        daemon.arm_config_changed(arm);
    }
}

fn notice(arm: &ArmId, place: &ArmPlace, state: TrustState) -> RepoTrustNotice {
    RepoTrustNotice {
        folder: place.folder.clone(),
        arm: Some(arm.clone()),
        repo: Some(place.repo.clone()),
        state,
    }
}

async fn check_and_keep(daemon: &Arc<Daemon>, place: &ArmPlace) -> Result<bool, RpcError> {
    let changing = Arc::clone(daemon);
    let place = place.clone();
    let passes = in_background(move || {
        let home = &changing.config().home;
        changing.trust().change_records(|| {
            let looked = worktree::look(home, &place);
            if let Err(error) = worktree::keep_what_passed(home, &place, &looked) {
                tracing::warn!(%error, "can't write a worktree's trust record");
            }
            looked.passes()
        })
    });
    passes.await
}

async fn look(daemon: &Arc<Daemon>, arm: &ArmId) -> Result<(ArmPlace, Look), RpcError> {
    let place = placed(daemon, arm)?;
    let home = daemon.config().home.clone();
    in_background(move || {
        let looked = worktree::look(&home, &place);
        (place, looked)
    })
    .await
}

fn placed(daemon: &Daemon, arm: &ArmId) -> Result<ArmPlace, RpcError> {
    let (file, record) = arm_record(daemon, arm)?;
    let worktree = &worktree_on_disk(&record)?.worktree;
    Ok(place(daemon, &file, &record.agent, &record.repo, worktree))
}

fn place(
    daemon: &Daemon,
    file: &SessionFile,
    agent: &str,
    repo: &RepoId,
    worktree: &Path,
) -> ArmPlace {
    ArmPlace {
        session: file.session.clone(),
        folder: file.folder_of(repo).unwrap_or(worktree).to_path_buf(),
        worktree: worktree.to_path_buf(),
        repo: repo.clone(),
        agent: AgentConfig {
            shown_name: daemon.agents().shown_name(agent),
            paths: daemon
                .agents()
                .profile(agent)
                .map(|profile| profile.repo_config)
                .unwrap_or_default(),
        },
    }
}

fn without_repo_config(daemon: &Daemon, spec: &ArmSpec, folders: &[PathBuf]) -> Option<StartPlan> {
    let untrusted = daemon.agents().untrusted(&spec.agent)?;
    let plan = spec.plan.clone()?;
    Some(delivery::apply_for_folders(plan, &untrusted, folders))
}

fn cant_skip_the_repos_config(spec: &ArmSpec, folder: &Path) -> Failure {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    let name = name.to_string_lossy();
    not_trusted(format!(
        "{} can't start. {} can't skip the config in {name}, and you haven't trusted it.",
        spec.arm, spec.shown_name
    ))
}

fn cant_skip_the_worktrees_config(spec: &ArmSpec) -> Failure {
    not_trusted(format!(
        "{arm} can't start. {} can't skip the config in {arm}'s worktree, and it isn't what you trusted.",
        spec.shown_name,
        arm = spec.arm,
    ))
}

fn not_trusted(message: String) -> Failure {
    Failure {
        code: code::NOT_TRUSTED,
        message,
        details: None,
    }
}
