use std::path::PathBuf;
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::learner::{Ability, LearnerClearParams, LearnerClearResult, Question};

use super::debt::{OpenSkip, RepoFile};
use super::events::{Answer, Event, Outcome, What};
use super::save;
use crate::daemon::Daemon;
use crate::loops::changes;
use crate::practice::answer::Mark;
use crate::practice::helper;
use crate::practice::words::ToExplain;
use crate::worktrees::target;

struct Code {
    folder: PathBuf,
    text: String,
}

pub async fn explain(
    daemon: &Arc<Daemon>,
    params: &LearnerClearParams,
) -> Result<LearnerClearResult, RpcError> {
    if params.text.trim().is_empty() {
        return Err(RpcError::invalid_request("Write what the code does first."));
    }
    let skip = open_skip(daemon, &params.debt)?;
    let file = skip.files().next();
    let file = file.ok_or_else(|| RpcError::invalid_request("This question has no file."))?;
    let code = code_of(daemon, &skip, &file).await;
    let code = code.ok_or_else(|| RpcError::invalid_request("The code is gone."))?;
    let explains = ToExplain {
        path: &file.path,
        code: &code.text,
    };
    let checked =
        helper::check_what_you_explain(daemon, &code.folder, &explains, &params.text).await;
    let checked = match checked {
        Ok(checked) => checked,
        Err(why) => return Ok(LearnerClearResult::NotChecked { why }),
    };
    let is_right = checked.mark == Mark::Right;
    if let Some(outcome) = outcome_of(is_right, params.is_second) {
        let answered = answered(&skip, &file, outcome, params.seconds);
        save(daemon, Some(&file.repo), answered)?;
    }
    if !is_right {
        return Ok(LearnerClearResult::Gap { gap: checked.gap });
    }
    clear(daemon, &skip.debt, &[file])?;
    Ok(LearnerClearResult::Right { why: checked.why })
}

pub fn clear(daemon: &Arc<Daemon>, picked: &str, explained: &[RepoFile]) -> Result<(), RpcError> {
    let skips = daemon.learner().open_skips().into_iter();
    for skip in skips.filter(|skip| skip.debt == picked || is_all_in(skip, explained)) {
        for part in skip.parts {
            let cleared = What::Cleared {
                debt: skip.debt.clone(),
            };
            let event = Event {
                concepts: part.concepts,
                ..Event::now(cleared).about(part.files)
            };
            save(daemon, part.repo.as_ref(), event)?;
        }
    }
    Ok(())
}

fn is_all_in(skip: &OpenSkip, explained: &[RepoFile]) -> bool {
    let mut files = skip.files().peekable();
    files.peek().is_some() && files.all(|file| explained.contains(&file))
}

fn open_skip(daemon: &Daemon, debt: &str) -> Result<OpenSkip, RpcError> {
    let mut skips = daemon.learner().open_skips().into_iter();
    skips
        .find(|skip| skip.debt == debt)
        .ok_or_else(|| RpcError::not_found("debt", debt))
}

fn outcome_of(is_right: bool, is_second: bool) -> Option<Outcome> {
    match (is_right, is_second) {
        (true, false) => Some(Outcome::Right),
        (true, true) => Some(Outcome::Close),
        (false, true) => Some(Outcome::Wrong),
        (false, false) => None,
    }
}

fn answered(skip: &OpenSkip, file: &RepoFile, outcome: Outcome, seconds: u32) -> Event {
    let answer = Answer {
        question: Question::ExplainBack,
        ability: Ability::Understanding,
        outcome,
        confidence: None,
        seconds,
    };
    let part = skip
        .parts
        .iter()
        .find(|part| part.repo.as_ref() == Some(&file.repo));
    Event {
        concepts: part.map(|part| part.concepts.clone()).unwrap_or_default(),
        ..Event::now(What::Answered(answer)).about(vec![file.path.clone()])
    }
}

async fn code_of(daemon: &Arc<Daemon>, skip: &OpenSkip, file: &RepoFile) -> Option<Code> {
    let session = skip.session(&daemon.sessions_made_at());
    let session = session.and_then(|session| daemon.session_file(&session).ok());
    let shown = session.iter().flat_map(target::everything_shown);
    for own in shown.filter(|own| own.repo == file.repo) {
        if let Some(text) = changes::change_to(daemon, &own, &file.path).await {
            let folder = own.text_folder().to_path_buf();
            return Some(Code { folder, text });
        }
    }
    let of_the_session = session.as_ref().and_then(|own| own.folder_of(&file.repo));
    let repos = daemon.list_repos().repos.into_iter();
    let same_repo = repos.filter(|listed| listed.repo == file.repo);
    let folders = same_repo.flat_map(|listed| listed.folders);
    let mut folders = of_the_session.map(PathBuf::from).into_iter().chain(folders);
    folders.find_map(|folder| {
        let text = changes::text_in(&folder.join(&file.path))?;
        Some(Code { folder, text })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_first_gap_counts_for_nothing_and_a_second_one_is_wrong() {
        assert_eq!(outcome_of(true, false), Some(Outcome::Right));
        assert_eq!(outcome_of(true, true), Some(Outcome::Close));
        assert_eq!(outcome_of(false, false), None);
        assert_eq!(outcome_of(false, true), Some(Outcome::Wrong));
    }
}
