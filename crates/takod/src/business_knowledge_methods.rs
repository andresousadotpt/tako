use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::business_knowledge::{
    KeepRuleParams, KeepRuleResult, KeptRules, RuleInAPromptParams, RuleInAPromptResult,
};
use tako_protocol::storage::{FileError, RepoId};
use tako_protocol::types::{Empty, SessionId};
use tako_protocol::{RpcError, code};

use crate::business_knowledge::{self, RepoToRead, file};
use crate::daemon::Daemon;
use crate::error::without_code;
use crate::params::field;
use crate::{repo_methods, scratch};

const LONGEST_RULE: usize = 2000;

pub fn list(daemon: &Daemon, params: Option<&Value>) -> Result<KeptRules, RpcError> {
    let repo: RepoId = field(params, "repo")?;
    repo_methods::one_of_yours(daemon, &repo)?;
    let home = &daemon.config().home;
    let path = file::path(home, &repo);
    let (rules, error) = match file::read(home, &repo) {
        Ok(text) => (file::rules_in(&text).map(str::to_string).collect(), None),
        Err(error) => (Vec::new(), Some(cant_read(path.clone(), &error))),
    };
    Ok(KeptRules {
        file: path,
        rules,
        error,
    })
}

pub async fn find(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<RuleInAPromptResult, RpcError> {
    let RuleInAPromptParams { session, prompt } = RuleInAPromptParams {
        session: field(params.as_ref(), "session")?,
        prompt: field(params.as_ref(), "prompt")?,
    };
    let task = daemon.task(&session).map(|task| task.task);
    if business_knowledge::find::rules_in(&prompt).is_empty() {
        return Ok(RuleInAPromptResult::default());
    }
    let mut repos = Vec::new();
    for (repo, folder) in repos_that_keep_rules(&daemon, &session)? {
        let listed = daemon.file_lists().files(&folder).await;
        let files = listed.map(|listed| listed.paths.iter().map(ToString::to_string).collect());
        repos.push(RepoToRead {
            repo,
            folder,
            files: files.unwrap_or_default(),
        });
    }
    let home = daemon.config().home.clone();
    let looked = move || business_knowledge::rule_to_keep(&home, &prompt, &repos);
    let found = tokio::task::spawn_blocking(looked)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?
        .map_err(|error| RpcError::internal(without_code(&error)))?;
    let found = found.filter(|_| daemon.rule_offers().is_the_first_of(&session, task));
    Ok(RuleInAPromptResult { found })
}

pub fn keep(daemon: &Daemon, params: Option<&Value>) -> Result<KeepRuleResult, RpcError> {
    let KeepRuleParams { repo, rule, .. } = rule_from(daemon, params)?;
    if !tako_redact::secret_lines(&rule, &daemon.secret_values()).is_empty() {
        return Err(RpcError::new(
            code::HAS_A_SECRET,
            "This line has a secret. Take it out, then keep it.",
        ));
    }
    let home = &daemon.config().home;
    file::add(home, &repo, &rule).map_err(|error| cant_save(&error))?;
    let file = file::path(home, &repo);
    Ok(KeepRuleResult { rule, file })
}

pub fn take_back(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let KeepRuleParams { repo, rule, .. } = rule_from(daemon, params)?;
    file::take_back(&daemon.config().home, &repo, &rule).map_err(|error| cant_save(&error))?;
    Ok(Empty {})
}

fn rule_from(daemon: &Daemon, params: Option<&Value>) -> Result<KeepRuleParams, RpcError> {
    let session: SessionId = field(params, "session")?;
    let repo: RepoId = field(params, "repo")?;
    let rule: String = field(params, "rule")?;
    let rule = file::on_one_line(&rule);
    if rule.is_empty() || rule.chars().count() > LONGEST_RULE {
        return Err(RpcError::invalid_params("rule"));
    }
    let repos = repos_that_keep_rules(daemon, &session)?;
    if !repos.iter().any(|(own, _)| *own == repo) {
        return Err(RpcError::not_found("repo", &repo.0));
    }
    Ok(KeepRuleParams {
        session,
        repo,
        rule,
    })
}

fn repos_that_keep_rules(
    daemon: &Daemon,
    session: &SessionId,
) -> Result<Vec<(RepoId, PathBuf)>, RpcError> {
    let home = &daemon.config().home;
    let entries = daemon.session_file(session)?.repos.into_iter();
    Ok(entries
        .filter(|entry| !scratch::holds(home, &entry.folder))
        .map(|entry| (entry.repo, entry.folder))
        .collect())
}

fn cant_read(path: PathBuf, error: &io::Error) -> FileError {
    FileError {
        path,
        line: None,
        column: None,
        message: without_code(error),
    }
}

fn cant_save(error: &io::Error) -> RpcError {
    let reason = without_code(error);
    RpcError::internal(format!("tako can't save the rule: {reason}."))
}
