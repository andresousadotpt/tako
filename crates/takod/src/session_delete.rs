use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::session::{
    ConfirmedWorktree, KeptBranch, SessionDeleteParams, SessionDeleteResult, UncommittedChangesData,
};
use tako_protocol::types::SessionId;

use crate::arm_methods;
use crate::arms::attach::arm_busy;
use crate::daemon::Daemon;
use crate::git::GitError;
use crate::params::field;
use crate::sessions::TakenOut;
use crate::sessions::file::SessionFile;
use crate::worktree_methods::git_failed;
use crate::worktrees::WORKTREES;
use crate::worktrees::live::{self, Target};
use crate::worktrees::remove::{self, Removal};

pub async fn delete(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<SessionDeleteResult, RpcError> {
    let params = SessionDeleteParams {
        session: field(params.as_ref(), "session")?,
        discard: field(params.as_ref(), "discard")?,
    };
    let file = daemon.session_file(&params.session)?;
    refuse_busy(&daemon, &file)?;
    refuse_to_lose_changes(&daemon, &file, &params.discard).await?;
    let taken = take_out_if_idle(&daemon, &params.session)?;
    match delete_everything(&daemon, &taken.file, &params.discard).await {
        Ok(kept_branches) => {
            daemon.session_deleted(&params.session);
            Ok(SessionDeleteResult { kept_branches })
        }
        Err(error) => {
            daemon.put_back_session(taken);
            Err(error)
        }
    }
}

fn take_out_if_idle(daemon: &Daemon, session: &SessionId) -> Result<TakenOut, RpcError> {
    refuse_busy(daemon, &daemon.session_file(session)?)?;
    daemon
        .take_out_session(session)
        .ok_or_else(|| RpcError::not_found("session", &session.0))
}

fn refuse_busy(daemon: &Daemon, file: &SessionFile) -> Result<(), RpcError> {
    let arms = daemon.arms();
    if let Some(attached) = file
        .arms
        .iter()
        .find(|record| arms.is_attached(&record.arm))
    {
        return Err(arm_busy(&attached.arm, true));
    }
    let in_turn = arms.in_turn();
    let working = arms
        .of_session(&file.session)
        .into_iter()
        .find(|arm| in_turn.contains(arm) || file.arm(arm).is_none());
    working.map_or(Ok(()), |arm| Err(arm_busy(&arm, false)))
}

async fn refuse_to_lose_changes(
    daemon: &Daemon,
    file: &SessionFile,
    confirmed: &[ConfirmedWorktree],
) -> Result<(), RpcError> {
    let mut worktrees = Vec::new();
    for target in live::targets(file) {
        let uncommitted = live::uncommitted(daemon, &target)
            .await
            .map_err(|error| git_failed(daemon, error))?;
        worktrees.extend(uncommitted);
    }
    let is_confirmed = worktrees.iter().all(|uncommitted| {
        confirmed.iter().any(|seen| {
            seen.worktree == uncommitted.worktree && seen.revision == uncommitted.revision
        })
    });
    if is_confirmed {
        Ok(())
    } else {
        Err(RpcError::uncommitted_changes(UncommittedChangesData {
            worktrees,
        }))
    }
}

async fn delete_everything(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    confirmed: &[ConfirmedWorktree],
) -> Result<Vec<KeptBranch>, RpcError> {
    arm_methods::stop_arms_of(daemon, &file.session).await;
    refuse_to_lose_changes(daemon, file, confirmed).await?;
    let mut kept = Vec::new();
    for target in live::targets(file) {
        let removed = remove_worktree(daemon, file, &target).await;
        kept.extend(removed.map_err(|error| git_failed(daemon, error))?);
        daemon.worktrees().forget(&target.worktree);
    }
    daemon
        .delete_session_files(&file.session)
        .map_err(|error| {
            RpcError::internal(format!("Can't delete the session's files: {error}"))
        })?;
    Ok(kept)
}

async fn remove_worktree(
    daemon: &Daemon,
    file: &SessionFile,
    target: &Target,
) -> Result<Vec<KeptBranch>, GitError> {
    let folder = file.folder_of(&target.repo).unwrap_or(&target.worktree);
    let removal = Removal {
        worktrees: daemon.config().home.join(WORKTREES),
        worktree: target.worktree.clone(),
        folder: folder.to_path_buf(),
        repo: target.repo.clone(),
        branch: target.branch.clone(),
        base: target.base.clone(),
    };
    let git = daemon.git().await;
    tokio::task::spawn_blocking(move || remove::remove(&git, &removal))
        .await
        .unwrap_or_else(|error| Err(GitError::Io(error.into())))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;
    use tako_protocol::code;

    use super::*;
    use crate::config::Config;
    use crate::tasks::add_task;

    fn api() -> SessionId {
        SessionId("api".to_string())
    }

    fn daemon_with_a_session(home: &tempfile::TempDir) -> Arc<Daemon> {
        let sessions = home.path().join("sessions");
        fs::create_dir(&sessions).unwrap();
        let file = "session: api\nmode: ask\nfolders: [/repos/api]\n";
        fs::write(sessions.join("api.yaml"), file).unwrap();
        let daemon = Daemon::new(Config::new(home.path().to_path_buf()));
        daemon.load_sessions();
        Arc::new(daemon)
    }

    async fn delete_api(daemon: &Arc<Daemon>) -> Result<SessionDeleteResult, RpcError> {
        let params = json!({"session": "api", "discard": []});
        delete(Arc::clone(daemon), Some(params)).await
    }

    #[tokio::test]
    async fn a_deleted_session_leaves_no_file_and_no_task() {
        let home = tempfile::tempdir().unwrap();
        let daemon = daemon_with_a_session(&home);
        add_task(&daemon, &api(), "Add retry.").unwrap();
        add_task(&daemon, &api(), "Add a limit.").unwrap();
        assert!(home.path().join("sessions/api/task-2.yaml").is_file());
        assert_eq!(
            delete_api(&daemon).await.unwrap(),
            SessionDeleteResult::default()
        );
        assert!(daemon.task(&api()).is_none());
        assert!(daemon.list_sessions().sessions.is_empty());
        let left = fs::read_dir(home.path().join("sessions")).unwrap().count();
        assert_eq!(left, 0);
    }

    #[tokio::test]
    async fn the_name_is_free_again_with_no_old_task() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("api");
        fs::create_dir(&folder).unwrap();
        let daemon = daemon_with_a_session(&home);
        add_task(&daemon, &api(), "Add retry.").unwrap();
        delete_api(&daemon).await.unwrap();
        assert_eq!(daemon.open_session(vec![folder], None).unwrap(), api());
        assert!(daemon.task(&api()).is_none());
        let first = add_task(&daemon, &api(), "Start again.").unwrap();
        assert_eq!(daemon.task(&api()).unwrap().task, first);
        assert!(home.path().join("sessions/api/task-1.yaml").is_file());
    }

    #[tokio::test]
    async fn a_session_that_takod_cant_delete_stays() {
        let home = tempfile::tempdir().unwrap();
        let daemon = daemon_with_a_session(&home);
        let file = home.path().join("sessions/api.yaml");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        let error = delete_api(&daemon).await.unwrap_err();
        assert_eq!(error.code, code::INTERNAL_ERROR);
        assert_eq!(daemon.list_sessions().sessions.len(), 1);
    }

    #[tokio::test]
    async fn a_second_delete_is_not_found() {
        let home = tempfile::tempdir().unwrap();
        let daemon = daemon_with_a_session(&home);
        delete_api(&daemon).await.unwrap();
        let error = delete_api(&daemon).await.unwrap_err();
        assert_eq!(error.code, code::NOT_FOUND);
    }
}
