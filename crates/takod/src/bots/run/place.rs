use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::bot::{PullRequestHead, StartedBy};

use crate::bots::found::Found;
use crate::daemon::Daemon;
use crate::definitions::bot::Bot;
use crate::git_host_methods::in_background;
use crate::repo_folder::RepoFolder;
use crate::session_methods::identify_folders;
use crate::sessions;
use crate::switches::check_trust;

const ONE_REPO: &str = "tako can't run a bot in more than one repo yet. Keep one in repos.";
const FROM_HOME: &str = "~/";

pub fn folder_of(daemon: &Daemon, found: &Found, bot: &Bot) -> Option<PathBuf> {
    let its_repo = || bot.repos.first().map(|repo| in_your_home(daemon, repo));
    found.folder.clone().or_else(its_repo)
}

pub async fn find(
    daemon: &Arc<Daemon>,
    found: &Found,
    bot: &Bot,
) -> Result<Option<PathBuf>, RpcError> {
    let folder = match (&found.folder, bot.repos.as_slice()) {
        (Some(own), _) => own.clone(),
        (None, []) => return Ok(None),
        (None, [repo]) => in_your_home(daemon, repo),
        (None, _) => return Err(RpcError::invalid_request(ONE_REPO)),
    };
    sessions::check_folders(std::slice::from_ref(&folder))?;
    check_trust(daemon, found.id.repo.as_ref(), &folder).await?;
    let identified = identify_folders(daemon, vec![folder.clone()]).await;
    let is_a_repo = identified.repo_of(&folder).is_some() && !identified.is_plain(&folder);
    if !is_a_repo {
        let message = format!(
            "{} isn't a git repo with a commit. A bot works in a worktree of a repo.",
            folder.display()
        );
        return Err(RpcError::invalid_request(message));
    }
    Ok(Some(folder))
}

pub async fn start_at(
    daemon: &Arc<Daemon>,
    folder: Option<&Path>,
    started_by: &StartedBy,
) -> Result<Option<PullRequestHead>, RpcError> {
    let StartedBy::PullRequests { changes } = started_by else {
        return Ok(None);
    };
    let first = changes
        .iter()
        .find_map(|change| Some((change.number, change.head.clone()?)));
    let (Some((number, head)), Some(folder)) = (first, folder) else {
        return Ok(None);
    };
    let folder = RepoFolder::open(Arc::clone(daemon), folder.to_path_buf()).await;
    let commit = head.commit.clone();
    let fetched = in_background(move || folder.fetch_head(number, &commit)).await;
    fetched.map_err(|error| {
        let message = error.message;
        RpcError::invalid_request(format!(
            "tako can't get the newest commit of pull request {number}: {message}"
        ))
    })?;
    Ok(Some(head))
}

fn in_your_home(daemon: &Daemon, repo: &str) -> PathBuf {
    let in_home = repo.strip_prefix(FROM_HOME);
    match (in_home, daemon.config().user_home()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(repo),
    }
}
