use std::path::Path;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::pull_request::{
    DeleteWorktreeParams, DraftChange, KeepWorktreeParams, PullRequestOpenParams, PullRequests,
};
use tako_protocol::types::SessionId;

use crate::daemon::Daemon;
use crate::params::field;
use crate::pull_requests::file::Saved;
use crate::pull_requests::{check, clean_up, draft, ended, open, relink};
use crate::worktrees::live;

pub async fn get(daemon: Arc<Daemon>, params: Option<Value>) -> Result<PullRequests, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    draft::read(&daemon, &session).await.map(|read| read.state)
}

pub async fn check_ended(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<PullRequests, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    ended::check(&daemon, &session).await?;
    tell_apps(&daemon, &session).await
}

pub async fn edit(daemon: Arc<Daemon>, params: Option<Value>) -> Result<PullRequests, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    let change: DraftChange = field(params.as_ref(), "change")?;
    refuse_other_worktrees(&daemon, &session, &change)?;
    let known_values = daemon.secret_values();
    let is_a_move = matches!(change, DraftChange::Order { .. });
    daemon.pull_requests().change(&session, |saved| {
        apply(saved, change, &known_values);
    });
    let state = tell_apps(&daemon, &session).await?;
    if is_a_move {
        relink::after_a_move(&daemon, &session, state.pull_requests.len());
    }
    Ok(state)
}

pub async fn open(daemon: Arc<Daemon>, params: Option<Value>) -> Result<PullRequests, RpcError> {
    let params = PullRequestOpenParams {
        session: field(params.as_ref(), "session")?,
        revision: field(params.as_ref(), "revision")?,
        passed_secrets: field(params.as_ref(), "passed_secrets")?,
    };
    open::open(daemon, params).await
}

pub async fn check_summary(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<PullRequests, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    check::start(&daemon, &session).await
}

pub async fn stop_check(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<PullRequests, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    daemon.session_file(&session)?;
    check::stop(&daemon, &session).await;
    tell_apps(&daemon, &session).await
}

pub async fn keep_worktree(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<PullRequests, RpcError> {
    let params = KeepWorktreeParams {
        session: field(params.as_ref(), "session")?,
        worktree: field(params.as_ref(), "worktree")?,
    };
    refuse_unknown(&daemon, &params.session, &[&params.worktree])?;
    let store = daemon.pull_requests();
    store.change(&params.session, |saved| {
        saved.repo_mut(&params.worktree).keeps_worktree = true;
    });
    store.leave_worktree(&params.session, &params.worktree, None);
    tell_apps(&daemon, &params.session).await
}

pub async fn delete_worktree(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<PullRequests, RpcError> {
    let params = DeleteWorktreeParams {
        session: field(params.as_ref(), "session")?,
        discard: field(params.as_ref(), "discard")?,
    };
    refuse_unknown(&daemon, &params.session, &[&params.discard.worktree])?;
    let removed = clean_up::remove_and_lose(&daemon, &params.session, &params.discard).await;
    let state = tell_apps(&daemon, &params.session).await?;
    removed.map(|()| state)
}

async fn tell_apps(daemon: &Arc<Daemon>, session: &SessionId) -> Result<PullRequests, RpcError> {
    let state = draft::read(daemon, session).await?.state;
    daemon.pull_requests_changed(&state);
    Ok(state)
}

fn refuse_other_worktrees(
    daemon: &Daemon,
    session: &SessionId,
    change: &DraftChange,
) -> Result<(), RpcError> {
    let named: Vec<&Path> = match change {
        DraftChange::Summary { .. } => Vec::new(),
        DraftChange::Title { worktree, .. }
        | DraftChange::CommitMessage { worktree, .. }
        | DraftChange::Include { worktree, .. } => {
            vec![worktree]
        }
        DraftChange::Order { worktrees } => worktrees.iter().map(AsRef::as_ref).collect(),
    };
    refuse_unknown(daemon, session, &named)
}

fn refuse_unknown(daemon: &Daemon, session: &SessionId, named: &[&Path]) -> Result<(), RpcError> {
    let targets = live::targets(&daemon.session_file(session)?);
    let unknown = named
        .iter()
        .find(|named| !targets.iter().any(|target| target.worktree == **named));
    match unknown {
        Some(worktree) => Err(RpcError::not_found(
            "worktree",
            &worktree.display().to_string(),
        )),
        None => Ok(()),
    }
}

fn apply(saved: &mut Saved, change: DraftChange, known_values: &[String]) {
    match change {
        DraftChange::Summary { text } => {
            saved.summary = tako_redact::redact(&text, known_values);
        }
        DraftChange::Title { worktree, title } => {
            let title = one_redacted_line(&title, known_values);
            saved.repo_mut(&worktree).title = (!title.is_empty()).then_some(title);
        }
        DraftChange::CommitMessage { worktree, text } => {
            saved.repo_mut(&worktree).commit_message = one_redacted_line(&text, known_values);
        }
        DraftChange::Order { worktrees } => saved.order = worktrees,
        DraftChange::Include { worktree, included } => {
            saved.include(&worktree, included);
        }
    }
}

fn one_redacted_line(text: &str, known_values: &[String]) -> String {
    let one_line = text.split_whitespace().collect::<Vec<&str>>().join(" ");
    tako_redact::redact(&one_line, known_values)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(text: &str) -> Option<String> {
        let mut saved = Saved::default();
        let change = DraftChange::Title {
            worktree: "/w/api".into(),
            title: text.to_string(),
        };
        apply(&mut saved, change, &["blue-door".to_string()]);
        saved.repos.remove(0).title
    }

    #[test]
    fn a_title_is_one_redacted_line_and_an_empty_one_goes_back_to_the_summary() {
        let expected = Some("Use [REDACTED] now".to_string());
        assert_eq!(title(" Use\nblue-door  now "), expected);
        assert_eq!(title(" \n"), None);
    }

    #[test]
    fn a_summary_loses_a_secret_and_keeps_its_lines() {
        let mut saved = Saved::default();
        let text = "One\n\nblue-door\n".to_string();
        apply(
            &mut saved,
            DraftChange::Summary { text },
            &["blue-door".to_string()],
        );
        assert_eq!(saved.summary, "One\n\n[REDACTED]\n");
    }
}
