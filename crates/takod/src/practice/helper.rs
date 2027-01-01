use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::learner::WhyNotChecked;

use super::source_text::Code;
use super::words::{self, Checked, Facts, Sealed, ToExplain};
use crate::arms::model::EffortChoice;
use crate::arms::runner::ArmSpec;
use crate::arms::with_no_repo::{Helper, YourAgent};
use crate::copies::listing::often_holds_secrets;
use crate::daemon::Daemon;
use crate::marker;
use crate::rule_methods::agent_may_read;

const HELPER: Helper = Helper {
    name: "practice-words",
    session: "practice:words",
};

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
    let verdict = verdict_on(daemon, |sealed| words::prompt(facts, text, sealed)).await;
    verdict.ok()
}

pub async fn check_what_you_explain(
    daemon: &Arc<Daemon>,
    folder: &Path,
    explains: &ToExplain<'_>,
    text: &str,
) -> Result<Checked, WhyNotChecked> {
    if !may_be_sent(daemon, folder, Path::new(explains.path)) {
        return Err(WhyNotChecked::AgentsCantReadTheFile);
    }
    verdict_on(daemon, |sealed| {
        words::prompt_to_explain(explains, text, sealed)
    })
    .await
}

async fn verdict_on(
    daemon: &Arc<Daemon>,
    prompt: impl FnOnce(&Sealed) -> String,
) -> Result<Checked, WhyNotChecked> {
    if daemon.refuse_new_work().is_err() {
        return Err(WhyNotChecked::NoAgentIsReady);
    }
    let agent = YourAgent::of(daemon).ok_or(WhyNotChecked::NoAgentIsReady)?;
    let spec = HELPER.spec(daemon, agent).await;
    let mut spec =
        spec.map_err(|reason| nobody_checks(daemon, &reason, WhyNotChecked::NoAgentIsReady))?;
    spec.model.effort = EffortChoice::Lowest;
    let answer = ask(daemon, spec, prompt).await;
    let answer =
        answer.map_err(|reason| nobody_checks(daemon, &reason, WhyNotChecked::NoAnswer))?;
    let verdict = answer.and_then(|answer| words::read_verdict(&answer, &daemon.secret_values()));
    verdict.ok_or(WhyNotChecked::NoAnswer)
}

fn nobody_checks(daemon: &Daemon, reason: &str, why: WhyNotChecked) -> WhyNotChecked {
    let reason = tako_redact::redact(reason, &daemon.secret_values());
    tracing::warn!(reason, "nobody checks what you wrote");
    why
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
    spec: ArmSpec,
    prompt: impl FnOnce(&Sealed) -> String,
) -> Result<Option<String>, String> {
    let marker = marker::random().map_err(|error| error.to_string())?;
    let prompt = prompt(&Sealed {
        marker: &marker,
        known_values: &daemon.secret_values(),
    });
    let waits = daemon.config().practice_words;
    let helper = daemon.practice_words();
    helper.ask(daemon, spec, &prompt, waits, || true).await
}
