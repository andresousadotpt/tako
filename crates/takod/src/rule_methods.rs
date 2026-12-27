use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tako_protocol::RpcError;
use tako_protocol::rule::{
    PermissionRule, PermissionRuleChangeParams, PermissionRuleListParams, PermissionRuleListResult,
    RuleError, RuleList, RuleScope,
};
use tako_protocol::types::Empty;

use crate::daemon::Daemon;
use crate::file_methods::place_of;
use crate::params::field;
use crate::rules::action::Action;
use crate::rules::load::{self, PERMISSIONS_KEY};
use crate::rules::repo;
use crate::rules::rule::{self, Rule};
use crate::rules::scope::{Broken, Listed};
use crate::rules::set::Verdict;
use crate::rules::write::{self, Change, RepoEdit, WriteError};
use crate::trust::links::why_tako_ignores;
use crate::trust_methods;

pub fn list(daemon: &Daemon, params: Option<&Value>) -> Result<PermissionRuleListResult, RpcError> {
    let params = PermissionRuleListParams {
        session: field(params, "session")?,
    };
    let folders = match &params.session {
        Some(session) => daemon.session_folders(session)?,
        None => Vec::new(),
    };
    let merged = load::merged(daemon, &folders);
    Ok(PermissionRuleListResult {
        rules: merged.rules.iter().map(listed_rule).collect(),
        errors: merged.broken.iter().map(rule_error).collect(),
    })
}

pub fn add(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    change(daemon, params, Change::Add)
}

pub fn remove(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    change(daemon, params, Change::Remove)
}

fn change(daemon: &Daemon, params: Option<&Value>, change: Change) -> Result<Empty, RpcError> {
    let params = PermissionRuleChangeParams {
        scope: field(params, "scope")?,
        folder: field(params, "folder")?,
        list: field(params, "list")?,
        rule: field(params, "rule")?,
    };
    let rule =
        rule::parse(&params.rule).map_err(|message| RpcError::bad_rule(&params.rule, &message))?;
    match params.scope {
        RuleScope::Global => change_global(daemon, params.list, &rule, change)?,
        RuleScope::Repo => change_repo(daemon, &params, &rule, change)?,
        RuleScope::Shipped | RuleScope::Bot => return Err(RpcError::invalid_params("scope")),
    }
    Ok(Empty {})
}

fn change_global(
    daemon: &Daemon,
    list: RuleList,
    rule: &Rule,
    change: Change,
) -> Result<(), RpcError> {
    daemon.reload_settings();
    let key = [PERMISSIONS_KEY.to_string(), list.key().to_string()];
    let shown = daemon
        .settings()
        .values
        .pointer(&format!("/{PERMISSIONS_KEY}/{}", list.key()))
        .cloned()
        .unwrap_or(Value::Null);
    let value =
        write::changed_list(&shown, rule, change).map_err(|error| write_error(error, rule))?;
    if value == shown {
        return Ok(());
    }
    let params = json!({ "key": key, "value": value, "shown": shown });
    daemon.set_setting(Some(&params)).map(|_| ())
}

fn change_repo(
    daemon: &Daemon,
    params: &PermissionRuleChangeParams,
    rule: &Rule,
    change: Change,
) -> Result<(), RpcError> {
    if params.list == RuleList::Drop {
        return Err(RpcError::invalid_params("list"));
    }
    let folder = repo_folder(params.folder.as_deref())?;
    let file = repo::rules_file(&folder);
    let own = daemon.trust().repo_or_folder(&folder);
    if let Some(why) = why_tako_ignores(&folder, &file, own) {
        return Err(write_error(WriteError::Broken(why), rule));
    }
    let edit = write::edit_repo_file(&file, params.list, rule, change)
        .map_err(|error| write_error(error, rule))?;
    record_own_write(daemon, &folder, &edit)?;
    write::save_repo_file(&file, &edit.after).map_err(|error| write_error(error, rule))?;
    trust_methods::check_now(daemon, &folder);
    Ok(())
}

fn record_own_write(daemon: &Daemon, folder: &Path, edit: &RepoEdit) -> Result<(), RpcError> {
    match repo::record_own_write(daemon, folder, edit) {
        Ok(true) => Ok(()),
        Ok(false) => {
            let own = daemon.trust().repo_or_folder(folder);
            Err(RpcError::not_trusted(folder, own))
        }
        Err(error) => Err(RpcError::internal(format!(
            "Can't write the trust record: {error}"
        ))),
    }
}

fn repo_folder(folder: Option<&Path>) -> Result<PathBuf, RpcError> {
    let folder = folder.ok_or_else(|| RpcError::invalid_params("folder"))?;
    let is_folder = folder.is_absolute() && fs::metadata(folder).is_ok_and(|meta| meta.is_dir());
    if is_folder {
        Ok(folder.to_path_buf())
    } else {
        Err(RpcError::bad_folder(folder))
    }
}

fn write_error(error: WriteError, rule: &Rule) -> RpcError {
    match error {
        WriteError::NotFound => RpcError::not_found("rule", &rule.to_string()),
        WriteError::Broken(message) => {
            RpcError::internal(format!("Can't edit the rule list: {message}"))
        }
        WriteError::Disk(error) => RpcError::internal(format!("Can't write the rule: {error}")),
    }
}

fn listed_rule(listed: &Listed) -> PermissionRule {
    PermissionRule {
        scope: listed.scope,
        list: listed.list,
        rule: listed.rule.to_string(),
        file: listed.file.clone(),
    }
}

fn rule_error(broken: &Broken) -> RuleError {
    RuleError {
        scope: broken.scope,
        list: broken.list,
        rule: broken.text.clone(),
        file: broken.file.clone(),
        line: line_of(broken.file.as_deref(), &broken.text),
        message: broken.message.clone(),
    }
}

fn line_of(file: Option<&Path>, text: &str) -> Option<u32> {
    let contents = fs::read_to_string(file?).ok()?;
    let (line, _) = place_of(&contents, text)?;
    u32::try_from(line).ok()
}

pub fn agent_may_read<const N: usize>(
    daemon: &Daemon,
    folder: &Path,
    session_folders: &[PathBuf],
    paths: [&PathBuf; N],
) -> bool {
    let mut roots = vec![folder.to_path_buf()];
    roots.extend(session_folders.iter().cloned());
    let bases = load::bases(daemon, &roots);
    let rules = daemon
        .ghost_predictions()
        .rules
        .rules(daemon, session_folders, bases);
    let reads = paths.map(|path| Action::Read(path.clone()));
    let verdict = rules.verdict(&reads, true);
    matches!(verdict, Verdict::Allow | Verdict::NotCovered)
}
