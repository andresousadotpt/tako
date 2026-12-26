use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::ArmId;
use tako_protocol::ghost_prediction::{GhostPrediction, GhostPredictionAskParams, Predictor};
use tako_protocol::language_server::MAX_TEXT_BYTES;
use tokio::time::sleep;

use crate::arm_methods::{self, Placement};
use crate::arms::model::EffortChoice;
use crate::arms::place::Place as ArmPlace;
use crate::arms::runner::ArmSpec;
use crate::arms::workplace::Workplace;
use crate::copies::listing::often_holds_secrets;
use crate::daemon::Daemon;
use crate::ghost_prediction::{self, Around, line_of};
use crate::language_servers::place::Place;
use crate::marker;
use crate::model_settings::{self, Resolved};
use crate::params::field;
use crate::rules::action::Action;
use crate::rules::load;
use crate::rules::set::Verdict;
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::trust_methods;

struct Author {
    agent: String,
    model: Option<Resolved>,
    from: Predictor,
}

pub async fn ask(daemon: Arc<Daemon>, params: Option<Value>) -> Result<GhostPrediction, RpcError> {
    let params = params.as_ref();
    let params = GhostPredictionAskParams {
        session: field(params, "session")?,
        path: field(params, "path")?,
        line: field(params, "line")?,
        before: field(params, "before")?,
        after: field(params, "after")?,
    };
    for (name, text) in [("before", &params.before), ("after", &params.after)] {
        if text.len() > MAX_TEXT_BYTES {
            return Err(RpcError::invalid_params(name));
        }
    }
    daemon.refuse_new_work()?;
    let file = daemon.session_file(&params.session)?;
    file.refuse_during_a_save()?;
    let (place, real) = Place::of(&file, &daemon.config().home, &params.path)
        .ok_or_else(|| RpcError::not_found("file", &params.path.display().to_string()))?;
    let paths = [&params.path, &real];
    let holds_secrets = paths.iter().any(|path| often_holds_secrets(path));
    if holds_secrets || !an_agent_may_read(&daemon, &place, paths) {
        return Ok(GhostPrediction::NotInThisFile);
    }
    let around = Around {
        path: real.strip_prefix(&place.real_folder).unwrap_or(&real),
        line: params.line,
        before: &params.before,
        after: &params.after,
    };
    let marker = marker::random().map_err(|error| RpcError::internal(error.to_string()))?;
    let prompt = ghost_prediction::prompt(&around, &marker, &daemon.secret_values());
    let author = author(&daemon, &file, &place)?;
    let from = author.from.clone();
    let spec = spec(&daemon, &file, &place, author).await?;
    let answered = ghost_prediction::ask(&daemon, spec, &prompt).await;
    let answered = answered.map_err(|reason| {
        let reason = tako_redact::redact(&reason, &daemon.secret_values());
        tracing::warn!(reason, session = %params.session, "no ghost prediction");
        RpcError::internal(reason)
    })?;
    Ok(answered
        .and_then(|answer| line_of(&answer))
        .map_or(GhostPrediction::Nothing, |text| GhostPrediction::Line {
            text,
            from,
        }))
}

pub fn connection_ended(daemon: &Arc<Daemon>) {
    if daemon.has_ready_app() {
        return;
    }
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        sleep(daemon.config().ghost_predictions.without_an_app).await;
        if !daemon.has_ready_app() {
            daemon.ghost_predictions().stop_all().await;
        }
    });
}

fn an_agent_may_read(daemon: &Daemon, place: &Place, paths: [&PathBuf; 2]) -> bool {
    let folders = &place.session_folders;
    let mut roots = vec![place.folder.clone()];
    roots.extend(folders.iter().cloned());
    let bases = load::bases(daemon, &roots);
    let rules = daemon
        .ghost_predictions()
        .rules
        .rules(daemon, folders, bases);
    let reads = paths.map(|path| Action::Read(path.clone()));
    let verdict = rules.verdict(&reads, true);
    matches!(verdict, Verdict::Allow | Verdict::NotCovered)
}

fn author(daemon: &Daemon, file: &SessionFile, place: &Place) -> Result<Author, RpcError> {
    if let Some(arm) = arm_in(file, &place.folder) {
        return Ok(Author {
            agent: arm.agent.clone(),
            model: arm.model.clone(),
            from: Predictor::Arm(arm.arm.clone()),
        });
    }
    let yours = model_settings::your_default(daemon);
    let picked = [file.model.as_ref(), yours.as_ref()].into_iter().flatten();
    let agent = picked
        .filter_map(|setting| setting.agent.clone())
        .next()
        .or_else(|| file.arms.first().map(|arm| arm.agent.clone()))
        .ok_or_else(|| RpcError::invalid_request("this session has no agent yet"))?;
    let shown_name = |agent: &str| daemon.agents().shown_name(agent);
    let model = model_settings::for_arm(&agent, None, file.model.clone(), yours, shown_name);
    Ok(Author {
        from: Predictor::Agent(shown_name(&agent)),
        model: model.unwrap_or_default(),
        agent,
    })
}

fn arm_in<'a>(file: &'a SessionFile, folder: &Path) -> Option<&'a ArmRecord> {
    file.arms.iter().find(|arm| arm.works_in(folder))
}

async fn spec(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    place: &Place,
    author: Author,
) -> Result<ArmSpec, RpcError> {
    let missing = || RpcError::not_found("folder", &place.folder.display().to_string());
    let arm = arm_in(file, &place.folder);
    let (repo, arm_place) = match arm {
        Some(arm) => (Some(arm.repo.clone()), arm.place.clone()),
        None => (place.repo.clone(), None),
    };
    let repo = match repo {
        Some(repo) => repo,
        None => trust_methods::repo_of(daemon, &place.folder)
            .await
            .ok_or_else(missing)?,
    };
    let placement = Placement {
        repo,
        workplace: Workplace::Join(arm_place.unwrap_or_else(|| ArmPlace::YourFolder {
            your_folder: place.folder.clone(),
        })),
        other_folders: Vec::new(),
    };
    let plan = arm_methods::plan(daemon, &author.agent).await?;
    let id = ArmId(format!("ghost-prediction-{}", file.session.0));
    let mut spec = arm_methods::arm_spec(
        daemon,
        file,
        &id,
        &author.agent,
        placement,
        plan,
        author.model,
    );
    spec.mode = PermissionMode::ReadOnly;
    spec.model.effort = EffortChoice::Lowest;
    Ok(spec)
}
