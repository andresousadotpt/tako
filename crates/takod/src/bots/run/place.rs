use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::RpcError;

use crate::bots::found::Found;
use crate::daemon::Daemon;
use crate::definitions::bot::Bot;
use crate::session_methods::{identify_folders, in_background};
use crate::switches::is_trusted_as;
use crate::{sessions, trust_methods};

const ONE_REPO: &str = "tako can't run a bot in more than one repo yet. Keep one in repos.";
const FROM_HOME: &str = "~/";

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
    check_trust(daemon, found, &folder).await?;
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

fn in_your_home(daemon: &Daemon, repo: &str) -> PathBuf {
    let in_home = repo.strip_prefix(FROM_HOME);
    match (in_home, daemon.config().user_home()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(repo),
    }
}

async fn check_trust(daemon: &Arc<Daemon>, found: &Found, folder: &Path) -> Result<(), RpcError> {
    let Some(repo) = found.id.repo.clone() else {
        return Ok(());
    };
    let (checking, folder) = (Arc::clone(daemon), folder.to_path_buf());
    in_background(move || {
        trust_methods::check_now(&checking, &folder);
        if is_trusted_as(&checking, &folder, &repo) {
            return Ok(());
        }
        let own = checking.trust().repo_or_folder(&folder);
        Err(RpcError::not_trusted(&folder, own))
    })
    .await?
}
