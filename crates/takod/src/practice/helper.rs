use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::arm::ArmId;
use tako_protocol::model::ModelSource;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::source_text::Code;
use super::words::{self, Checked, Facts, Sealed, ToExplain};
use crate::arm_methods::{self, Placement};
use crate::arms::model::EffortChoice;
use crate::arms::place::Place;
use crate::arms::runner::ArmSpec;
use crate::arms::workplace::Workplace;
use crate::copies::listing::often_holds_secrets;
use crate::daemon::Daemon;
use crate::marker;
use crate::model_settings::{self, Levels, Resolved};
use crate::rule_methods::agent_may_read;

const NAME: &str = "practice-words";
const NO_SESSION: &str = "practice:words";
const EMPTY_FOLDER: &str = "empty";

pub async fn check(
    daemon: &Arc<Daemon>,
    facts: &Facts<'_>,
    code: Option<&Code>,
    text: &str,
) -> Option<Checked> {
    let lines = facts.item.head.source.lines();
    let is_sent =
        |path: &str| code.is_some_and(|code| may_be_sent(daemon, code.folder(), Path::new(path)));
    if lines.is_some_and(|lines| !is_sent(&lines.path)) {
        return None;
    }
    verdict_on(daemon, |sealed| words::prompt(facts, text, sealed)).await
}

pub async fn check_what_you_explain(
    daemon: &Arc<Daemon>,
    folder: &Path,
    explains: &ToExplain<'_>,
    text: &str,
) -> Option<Checked> {
    if !may_be_sent(daemon, folder, Path::new(explains.path)) {
        return None;
    }
    verdict_on(daemon, |sealed| {
        words::prompt_to_explain(explains, text, sealed)
    })
    .await
}

async fn verdict_on(
    daemon: &Arc<Daemon>,
    prompt: impl FnOnce(&Sealed) -> String,
) -> Option<Checked> {
    if daemon.refuse_new_work().is_err() {
        return None;
    }
    let answered = ask(daemon, prompt).await;
    let known_values = daemon.secret_values();
    match answered {
        Ok(answer) => words::read_verdict(&answer?, &known_values),
        Err(reason) => {
            let reason = tako_redact::redact(&reason, &known_values);
            tracing::warn!(reason, "nobody checks what you wrote");
            None
        }
    }
}

fn may_be_sent(daemon: &Daemon, folder: &Path, file: &Path) -> bool {
    let path = folder.join(file);
    let real = real_path(folder, file);
    let paths = [&path, &real];
    let holds_secrets = paths.iter().any(|path| often_holds_secrets(path));
    let folders = [folder.to_path_buf()];
    !holds_secrets && agent_may_read(daemon, folder, &folders, paths)
}

fn real_path(folder: &Path, file: &Path) -> PathBuf {
    let in_the_real_folder = || {
        let real_folder = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
        real_folder.join(file)
    };
    fs::canonicalize(folder.join(file)).unwrap_or_else(|_| in_the_real_folder())
}

async fn ask(
    daemon: &Arc<Daemon>,
    prompt: impl FnOnce(&Sealed) -> String,
) -> Result<Option<String>, String> {
    let Some((agent, model)) = agent(daemon) else {
        return Ok(None);
    };
    let marker = marker::random().map_err(|error| error.to_string())?;
    let prompt = prompt(&Sealed {
        marker: &marker,
        known_values: &daemon.secret_values(),
    });
    let spec = spec(daemon, &agent, model).await?;
    let waits = daemon.config().practice_words;
    let helper = daemon.practice_words();
    helper.ask(daemon, spec, &prompt, waits, || true).await
}

fn agent(daemon: &Daemon) -> Option<(String, Option<Resolved>)> {
    let yours = model_settings::your_default(daemon);
    match yours.as_ref().and_then(|yours| yours.agent.clone()) {
        Some(agent) => {
            let levels = Levels::default().with(ModelSource::You, yours);
            Some((agent, levels.resolve()))
        }
        None => daemon.newest_arm().map(|arm| (arm.agent, arm.model)),
    }
}

async fn spec(
    daemon: &Arc<Daemon>,
    agent: &str,
    model: Option<Resolved>,
) -> Result<ArmSpec, String> {
    let plan = arm_methods::plan(daemon, agent).await;
    let plan = plan.map_err(|error| error.message)?;
    let placement = Placement {
        repo: RepoId(NAME.to_string()),
        workplace: Workplace::Join(Place::YourFolder {
            your_folder: empty_folder(&daemon.config().arm_temp),
        }),
        other_folders: Vec::new(),
    };
    let session = SessionId(NO_SESSION.to_string());
    let id = ArmId(NAME.to_string());
    let mut spec =
        arm_methods::read_only_spec(daemon, &session, &id, agent, placement, plan, model);
    spec.model.effort = EffortChoice::Lowest;
    Ok(spec)
}

fn empty_folder(arm_temp: &Path) -> PathBuf {
    arm_temp.join(NAME).join(EMPTY_FOLDER)
}
