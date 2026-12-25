use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::first_commit::{FirstCommit, RepoMakeParams, RepoMakeResult};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_protocol::worktree::GitFailedData;

use crate::arms::write_lock::Writer;
use crate::arms::writes;
use crate::daemon::Daemon;
use crate::first_commit::{self, CantMake, Make};
use crate::params::field;
use crate::plain_folders;
use crate::session_methods::{FolderRepos, identify_folders, in_background};
use crate::trust_methods;
use crate::worktree_methods::git_failed;
use crate::worktrees::live;

pub async fn first_commit(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<FirstCommit, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    let folder: PathBuf = field(params.as_ref(), "folder")?;
    refuse_a_folder_with_no_repo_to_make(&daemon, &session, &folder)?;
    let git = daemon.git().await;
    let looked_in = folder.clone();
    let looked = in_background(move || {
        let real = std::fs::canonicalize(&looked_in)?;
        first_commit::look(&git, &real, None)
    });
    let files = looked
        .await?
        .map_err(|error| refused(&daemon, &folder, error))?;
    Ok(files.first_commit())
}

pub async fn make(daemon: Arc<Daemon>, params: Option<Value>) -> Result<RepoMakeResult, RpcError> {
    let params = params.as_ref();
    let params = RepoMakeParams {
        session: field(params, "session")?,
        folder: field(params, "folder")?,
        leave_out: field(params, "leave_out")?,
        revision: field(params, "revision")?,
    };
    daemon.refuse_new_work()?;
    let (session, folder) = (params.session.clone(), params.folder.clone());
    refuse_a_folder_with_no_repo_to_make(&daemon, &session, &folder)?;
    let git = daemon.git().await;
    let lock = writes::lock_for_you(&daemon, &folder, Writer::NewRepo)?;
    daemon.send_started();
    let made = in_background(move || {
        first_commit::make(&Make {
            git: &git,
            folder: &params.folder,
            leave_out: &params.leave_out,
            revision: &params.revision,
        })
    })
    .await;
    daemon.send_ended();
    if let Err(error) = made? {
        return Err(refused(&daemon, &folder, error));
    }
    let repo = follow_the_repo(&daemon, &folder).await;
    drop(lock);
    show_again(&daemon, &session, &folder).await;
    repo.map(|repo| RepoMakeResult { repo })
}

fn refuse_a_folder_with_no_repo_to_make(
    daemon: &Daemon,
    session: &SessionId,
    folder: &Path,
) -> Result<(), RpcError> {
    let file = daemon.session_file(session)?;
    if !file.folders.iter().any(|one| one == folder) {
        return Err(RpcError::not_found("folder", &folder.to_string_lossy()));
    }
    if plain_folders::arms_only_read_in(daemon.config(), folder) {
        return Err(refused(daemon, folder, CantMake::HoldsTooMuch));
    }
    Ok(())
}

async fn follow_the_repo(daemon: &Arc<Daemon>, folder: &Path) -> Result<RepoId, RpcError> {
    let sessions = daemon.sessions_in(folder);
    let mut folders: Vec<PathBuf> = sessions.iter().map(|(_, folder)| folder.clone()).collect();
    folders.sort();
    folders.dedup();
    let identified = identify_folders(daemon, folders).await.repos;
    for (session, folder) in &sessions {
        let its_own: FolderRepos = identified
            .iter()
            .filter(|(identified, _)| identified == folder)
            .cloned()
            .collect();
        daemon.add_repos(session, &its_own);
    }
    let repo = identified.iter().find(|(one, _)| one == folder);
    let repo = repo.and_then(|(_, repo)| repo.clone());
    trust_methods::check_all(Arc::clone(daemon), identified).await;
    repo.ok_or_else(|| RpcError::internal("git made the repo, but tako can't read it."))
}

async fn show_again(daemon: &Arc<Daemon>, session: &SessionId, folder: &Path) {
    daemon.worktrees().plan_again();
    let file = daemon.session_file(session).ok();
    if let Some(target) = file.and_then(|file| live::target_in(&file, folder))
        && let Err(error) = live::read(daemon, &target, None).await
    {
        tracing::warn!(%error, "can't read a folder after its first commit");
    }
}

fn refused(daemon: &Daemon, folder: &Path, error: CantMake) -> RpcError {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    let name = name.to_string_lossy();
    let because = |output: String| {
        RpcError::git_failed(GitFailedData {
            command: None,
            exit: None,
            output,
            repo: None,
        })
    };
    match error {
        CantMake::Changed => RpcError::first_commit_changed(&name),
        CantMake::Failed(error) => git_failed(daemon, error),
        CantMake::AlreadyARepo => because(format!("{name} already has its first commit.")),
        CantMake::InsideARepo(repo) => because(format!(
            "{name} is inside the git repo in {}. Make the first commit there.",
            repo.display()
        )),
        CantMake::LinksInGit => because(format!(
            "The .git in {name} is a link or points to another folder, so tako leaves it alone. Make the first commit in a terminal."
        )),
        CantMake::HoldsTooMuch => because(format!(
            "{name} holds too much to show here. Make the first commit in a terminal."
        )),
        CantMake::NoNameInGit => because(
            "Git doesn't know your name and email yet. Set them in a terminal, then try again:\ngit config --global user.name \"Your Name\"\ngit config --global user.email \"you@example.com\""
                .to_string(),
        ),
        CantMake::GitignoreIsNoFile => because(format!(
            "The .gitignore in {name} is a link or a folder, so tako can't add to it."
        )),
        CantMake::GitIsBusy => because(format!(
            "Another git command works in {name}. If none does, delete .git/index.lock."
        )),
    }
}
