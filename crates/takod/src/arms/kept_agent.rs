use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Mutex, watch};
use tokio::time::{sleep, timeout};

use super::runner::ArmSpec;
use super::side_agent::{SideAgent, SideJob};
use crate::daemon::Daemon;
use crate::model_settings::Resolved;

const PROMPTS_PER_AGENT: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waits {
    pub answer: Duration,
    pub unused: Duration,
}

pub struct KeptAgent {
    job: SideJob,
    place: Mutex<Place>,
    stop: watch::Sender<()>,
}

#[derive(Default)]
struct Place {
    kept: Option<Kept>,
    answers: u64,
}

struct Kept {
    agent: SideAgent,
    who: Who,
    prompts: usize,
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

impl KeptAgent {
    pub fn new(job: SideJob) -> Arc<KeptAgent> {
        Arc::new(KeptAgent {
            job,
            place: Mutex::default(),
            stop: watch::Sender::default(),
        })
    }

    pub async fn stop(&self) {
        self.stop.send_replace(());
        self.place.lock().await.end().await;
    }

    pub async fn ask(
        self: &Arc<KeptAgent>,
        daemon: &Arc<Daemon>,
        spec: ArmSpec,
        prompt: &str,
        waits: Waits,
        is_still_wanted: impl FnOnce() -> bool,
    ) -> Result<Option<String>, String> {
        let mut stopped = self.stop.subscribe();
        let mut place = self.place.lock().await;
        if !is_still_wanted() {
            return Ok(None);
        }
        let name = spec.shown_name.clone();
        let answering = timeout(waits.answer, place.answer(daemon, spec, self.job, prompt));
        let answered = tokio::select! {
            _ = stopped.changed() => None,
            answered = answering => Some(answered),
        };
        if let Some(Ok(Ok(text))) = answered {
            place.answers += 1;
            self.stop_when_unused(place.answers, waits.unused);
            return Ok(Some(text));
        }
        place.end().await;
        match answered {
            None => Ok(None),
            Some(Ok(failed)) => failed.map(Some),
            Some(Err(_)) => Err(format!(
                "{name} didn't answer in {} seconds",
                waits.answer.as_secs()
            )),
        }
    }

    fn stop_when_unused(self: &Arc<KeptAgent>, last_answer: u64, unused: Duration) {
        let kept = Arc::clone(self);
        tokio::spawn(async move {
            sleep(unused).await;
            let mut place = kept.place.lock().await;
            if place.answers == last_answer {
                place.end().await;
            }
        });
    }
}

impl Place {
    async fn end(&mut self) {
        if let Some(kept) = self.kept.take() {
            kept.agent.stop().await;
        }
    }

    async fn answer(
        &mut self,
        daemon: &Arc<Daemon>,
        spec: ArmSpec,
        job: SideJob,
        prompt: &str,
    ) -> Result<String, String> {
        let who = Who::of(&spec);
        let goes_on = |kept: &Kept| kept.who == who && kept.prompts < PROMPTS_PER_AGENT;
        if !self.kept.as_ref().is_some_and(goes_on) {
            self.end().await;
            let agent = SideAgent::launch(daemon, spec, job).await?;
            self.kept = Some(Kept {
                agent,
                who,
                prompts: 0,
            });
        }
        match &mut self.kept {
            Some(kept) => {
                kept.prompts += 1;
                kept.agent.ask(prompt).await
            }
            None => Err("the agent stopped".to_string()),
        }
    }
}
