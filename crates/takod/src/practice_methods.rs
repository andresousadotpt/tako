use std::sync::Arc;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::Value;
use tako_protocol::learner::Question;
use tako_protocol::practice::{
    ItemRef, PracticeAnswerParams, PracticeAnswerResult, PracticeChanged, PracticeListResult,
    PracticeSetAsideParams, PracticeSourceParams, PracticeSourceResult, Recall, SetAside, Verdict,
};
use tako_protocol::task::Confidence;
use tako_protocol::types::Empty;
use tako_protocol::{RpcError, method};

use crate::daemon::Daemon;
use crate::learner;
use crate::learner::events::{Answer, Event, Outcome, What};
use crate::params::field;
use crate::practice::{
    Code, Drills, Item, ItemState, Mark, Marked, Named, Now, Rating, Review, Shelf, Source, mark,
    next_day, rating_days, shown,
};

const DRILLS: &str = "no_ai_drills";
const ITEM: &str = "practice item";

struct Clock {
    zone: TimeZone,
    at: Timestamp,
    drills: Drills,
}

impl Clock {
    fn of(daemon: &Daemon) -> Clock {
        let drills = daemon
            .settings()
            .values
            .get(DRILLS)
            .and_then(Value::as_bool);
        Clock {
            zone: TimeZone::system(),
            at: Timestamp::now(),
            drills: match drills {
                Some(true) => Drills::On,
                _ => Drills::Off,
            },
        }
    }

    fn now(&self) -> Now<'_> {
        Now {
            at: self.at,
            zone: &self.zone,
            drills: self.drills,
        }
    }
}

pub async fn list(daemon: Arc<Daemon>) -> Result<PracticeListResult, RpcError> {
    blocking(move || {
        let clock = Clock::of(&daemon);
        let now = clock.now();
        let queue = daemon.practice().queue(&now).map_err(disk_error)?;
        Ok(PracticeListResult {
            ready: queue.ready.iter().map(|own| shown(own, &now)).collect(),
            next: queue.next.map(|day| day.to_string()),
            broken: queue.broken,
        })
    })
    .await
}

pub async fn answer(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<PracticeAnswerResult, RpcError> {
    let params = PracticeAnswerParams {
        item: field(params.as_ref(), "item")?,
        reply: field(params.as_ref(), "reply")?,
        seconds: field(params.as_ref(), "seconds")?,
    };
    let own = named(&daemon, &params.item)?;
    let code = Code::of(&daemon, params.item.repo.as_ref(), &own.item).await;
    blocking(move || {
        let source = code.as_ref().and_then(Code::lines);
        let marked = mark(&own.item, &params.reply, source.as_deref());
        let marked = marked.map_err(RpcError::invalid_request)?;
        let diff = match &own.item.head.source {
            Source::Error(fixed) => Some(fixed.fix.clone()),
            _ if has_changed(&own.item) => code.as_ref().and_then(Code::what_changed),
            _ => None,
        };
        let result = save(&daemon, &params, &own, &marked)?;
        Ok(PracticeAnswerResult { diff, ..result })
    })
    .await
}

fn save(
    daemon: &Arc<Daemon>,
    params: &PracticeAnswerParams,
    own: &Named,
    marked: &Marked,
) -> Result<PracticeAnswerResult, RpcError> {
    let repo = params.item.repo.as_ref();
    let clock = Clock::of(daemon);
    let now = clock.now();
    let known = daemon.practice().known(repo, own, &now);
    let is_over = has_changed(&own.item);
    let mut result = PracticeAnswerResult {
        verdict: match marked.mark {
            Mark::Rated(_) => Verdict::Rated,
            Mark::Right => Verdict::Right,
            Mark::Wrong => Verdict::Wrong,
            Mark::CompareItYourself => Verdict::RateYourself {
                days: (!is_over).then(|| rating_days(known, &now)),
            },
        },
        answer: own.item.answer.clone(),
        right: marked.right.clone(),
        diff: None,
        comes_back: None,
    };
    let Some(rating) = marked.mark.rating() else {
        return Ok(result);
    };
    let review = Review {
        at: now.at,
        item: own.name.clone(),
        rating,
        seconds: params.seconds,
    };
    daemon.practice().review(repo, review).map_err(disk_error)?;
    if is_over {
        set_state(daemon, &params.item, own, Some(ItemState::Over))?;
    } else {
        result.comes_back = next_day(known, rating, &now);
    }
    let event = answered(&own.item, marked.mark, rating, params.seconds);
    if let Err(error) = learner::record(daemon, repo, event) {
        tracing::warn!(%error, "can't keep what a practice answer shows");
    }
    Ok(result)
}

fn answered(item: &Item, mark: Mark, rating: Rating, seconds: u32) -> Event {
    let is_right = rating != Rating::Again;
    let confidence = match mark {
        Mark::Rated(Recall::Easily) => Confidence::Certain,
        _ => Confidence::FairlySure,
    };
    let what = What::Answered(Answer {
        question: Question::Practice,
        ability: item.head.ability,
        outcome: if is_right {
            Outcome::Right
        } else {
            Outcome::Wrong
        },
        confidence: is_right.then_some(confidence),
        seconds,
    });
    let source = item.head.source.lines();
    let mut event =
        Event::now(what).about(source.map(|own| own.path.clone()).into_iter().collect());
    event.concepts.clone_from(&item.head.concepts);
    event
}

pub async fn set_aside(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = PracticeSetAsideParams {
        item: field(params.as_ref(), "item")?,
        to: field(params.as_ref(), "to")?,
    };
    blocking(move || {
        let own = named(&daemon, &params.item)?;
        let state = match params.to {
            SetAside::Flagged => Some(ItemState::Flagged),
            SetAside::TooHard => Some(ItemState::Later),
            SetAside::Back { has_changed } => has_changed.then_some(ItemState::Changed),
        };
        set_state(&daemon, &params.item, &own, state)?;
        Ok(Empty {})
    })
    .await
}

pub async fn source(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<PracticeSourceResult, RpcError> {
    let params = PracticeSourceParams {
        item: field(params.as_ref(), "item")?,
    };
    let own = named(&daemon, &params.item)?;
    let code = Code::of(&daemon, params.item.repo.as_ref(), &own.item).await;
    let text = blocking(move || Ok(code.as_ref().and_then(Code::lines))).await?;
    Ok(PracticeSourceResult { text })
}

pub fn notify_changed(daemon: &Daemon) {
    let clock = Clock::of(daemon);
    match daemon.practice().queue(&clock.now()) {
        Ok(queue) => {
            let ready = queue.ready.len();
            daemon.notify_apps(method::PRACTICE_CHANGED, PracticeChanged { ready });
        }
        Err(error) => tracing::warn!(%error, "can't count the ready practice items"),
    }
}

fn named(daemon: &Daemon, item: &ItemRef) -> Result<Named, RpcError> {
    let shelf = Shelf::of(&daemon.config().home, item.repo.as_ref());
    let own = shelf.named(&item.name).map_err(disk_error)?;
    own.ok_or_else(|| RpcError::not_found(ITEM, &item.name))
}

fn set_state(
    daemon: &Daemon,
    item: &ItemRef,
    own: &Named,
    state: Option<ItemState>,
) -> Result<(), RpcError> {
    let mut changed = own.item.clone();
    changed.head.state = state;
    let shelf = Shelf::of(&daemon.config().home, item.repo.as_ref());
    shelf.replace(&own.path, &changed).map_err(disk_error)
}

fn has_changed(item: &Item) -> bool {
    item.head.state == Some(ItemState::Changed)
}

fn disk_error(error: std::io::Error) -> RpcError {
    RpcError::internal(error.to_string())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, RpcError> + Send + 'static,
) -> Result<T, RpcError> {
    let done = tokio::task::spawn_blocking(work).await;
    done.map_err(|error| RpcError::internal(error.to_string()))?
}
