mod answer;
mod prompt;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tako_protocol::ghost_prediction::AGENT_TIMEOUT;

pub use self::answer::line_of;
pub use self::prompt::{Around, prompt};
use crate::arms::kept_agent::{KeptAgent, Waits};
use crate::arms::runner::ArmSpec;
use crate::arms::side_agent::SideJob;
use crate::daemon::Daemon;
use crate::rules::load::RuleCache;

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

pub struct GhostPredictions {
    newest: AtomicU64,
    agent: Arc<KeptAgent>,
    pub rules: RuleCache,
}

impl Default for GhostPredictions {
    fn default() -> GhostPredictions {
        GhostPredictions {
            newest: AtomicU64::default(),
            agent: KeptAgent::new(SideJob::GhostPrediction),
            rules: RuleCache::default(),
        }
    }
}

impl GhostPredictions {
    pub async fn stop_all(&self) {
        self.newest.fetch_add(1, Ordering::Relaxed);
        self.agent.stop().await;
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
    let number = predictions.newest.fetch_add(1, Ordering::Relaxed) + 1;
    let limits = &daemon.config().ghost_predictions;
    let waits = Waits {
        answer: limits.answer,
        unused: limits.unused,
    };
    let is_newest = || predictions.is_newest(number);
    let agent = &predictions.agent;
    agent.ask(daemon, spec, prompt, waits, is_newest).await
}
