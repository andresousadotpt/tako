mod answer;
mod prompt;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tako_protocol::ghost_prediction::AGENT_TIMEOUT;
use tokio::sync::{Mutex, watch};
use tokio::time::{sleep, timeout};

pub use self::answer::line_of;
pub use self::prompt::{Around, prompt};
use crate::arms::runner::ArmSpec;
use crate::arms::side_agent::{SideAgent, SideJob};
use crate::daemon::Daemon;
use crate::model_settings::Resolved;
use crate::rules::load::RuleCache;

const LINES_PER_AGENT: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    pub answer: Duration,
    pub unused: Duration,
    pub without_an_app: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            answer: AGENT_TIMEOUT,
            unused: Duration::from_secs(10 * 60),
            without_an_app: Duration::from_secs(30),
        }
    }
}

#[derive(Default)]
pub struct GhostPredictions {
    newest: AtomicU64,
    kept: Mutex<Option<Kept>>,
    stop: watch::Sender<()>,
    pub rules: RuleCache,
}

struct Kept {
    agent: SideAgent,
    who: Who,
    lines: usize,
    last_line: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Who {
    session: String,
    agent: String,
    folder: PathBuf,
    model: Option<Resolved>,
}

impl Who {
    fn of(spec: &ArmSpec) -> Who {
        Who {
            session: spec.session.0.clone(),
            agent: spec.agent.clone(),
            folder: spec.workplace.folder().to_path_buf(),
            model: spec.model.resolved.clone(),
        }
    }
}

impl GhostPredictions {
    pub async fn stop_all(&self) {
        self.newest.fetch_add(1, Ordering::Relaxed);
        self.stop.send_replace(());
        if let Some(kept) = self.kept.lock().await.take() {
            kept.agent.stop().await;
        }
    }

    async fn stop_unused(&self, last_line: u64) {
        let mut kept = self.kept.lock().await;
        if let Some(unused) = kept.take_if(|kept| kept.last_line == last_line) {
            unused.agent.stop().await;
        }
    }

    fn is_newest(&self, number: u64) -> bool {
        self.newest.load(Ordering::Relaxed) == number
    }
}

pub async fn ask(
    daemon: &Arc<Daemon>,
    spec: ArmSpec,
    prompt: &str,
) -> Result<Option<String>, String> {
    let predictions = daemon.ghost_predictions();
    let mut stopped = predictions.stop.subscribe();
    let number = predictions.newest.fetch_add(1, Ordering::Relaxed) + 1;
    let mut place = predictions.kept.lock().await;
    if !predictions.is_newest(number) {
        return Ok(None);
    }
    let who = Who::of(&spec);
    let name = spec.shown_name.clone();
    let limit = daemon.config().ghost_predictions.answer;
    let answering = timeout(limit, answer(daemon, &mut place, spec, who, prompt));
    let answered = tokio::select! {
        _ = stopped.changed() => None,
        answered = answering => Some(answered),
    };
    if let Some(Ok(Ok(text))) = answered {
        if let Some(kept) = place.as_mut() {
            kept.lines += 1;
            kept.last_line = number;
        }
        stop_when_unused(daemon, number);
        return Ok(Some(text));
    }
    if let Some(kept) = place.take() {
        kept.agent.stop().await;
    }
    match answered {
        None => Ok(None),
        Some(Ok(failed)) => failed.map(Some),
        Some(Err(_)) => Err(format!(
            "{name} didn't answer in {} seconds",
            limit.as_secs()
        )),
    }
}

async fn answer(
    daemon: &Arc<Daemon>,
    place: &mut Option<Kept>,
    spec: ArmSpec,
    who: Who,
    prompt: &str,
) -> Result<String, String> {
    let goes_on = |kept: &mut Kept| kept.who == who && kept.lines < LINES_PER_AGENT;
    if !place.as_mut().is_some_and(goes_on) {
        if let Some(old) = place.take() {
            old.agent.stop().await;
        }
        let agent = SideAgent::launch(daemon, spec, SideJob::GhostPrediction).await?;
        *place = Some(Kept {
            agent,
            who,
            lines: 0,
            last_line: 0,
        });
    }
    match place {
        Some(kept) => kept.agent.ask(prompt).await,
        None => Err("the agent stopped".to_string()),
    }
}

fn stop_when_unused(daemon: &Arc<Daemon>, last_line: u64) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        sleep(daemon.config().ghost_predictions.unused).await;
        daemon.ghost_predictions().stop_unused(last_line).await;
    });
}
