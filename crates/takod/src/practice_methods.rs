use std::sync::Arc;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::Value;
use tako_protocol::learner::{HowSkipped, Question};
use tako_protocol::practice::{
    ItemRef, PracticeAnswerParams, PracticeAnswerResult, PracticeChanged, PracticeListResult,
    PracticeOfferParams, PracticeOfferResult, PracticeOpenDrillParams, PracticeOpenDrillResult,
    PracticeQuickItemParams, PracticeQuickItemResult, PracticeReply, PracticeSetAsideParams,
    PracticeSourceParams, PracticeSourceResult, PracticeStopTestParams, Recall, SetAside, ShownGap,
    Tried, Verdict,
};
use tako_protocol::repo_settings::LearningDial;
use tako_protocol::storage::RepoId;
use tako_protocol::task::Confidence;
use tako_protocol::types::{Empty, SessionId};
use tako_protocol::{RpcError, method};
use tokio::task::spawn_blocking;
use tokio::time::sleep;

use crate::daemon::Daemon;
use crate::learner;
use crate::learner::events::{Answer, Event, Outcome, What};
use crate::learning::{dial_of, leaves_out_this_flash_round};
use crate::params::field;
use crate::practice::{
    AskedIn, Body, Checked, Code, Drills, Facts, Format, Item, ItemState, Mark, Marked, Named, Now,
    ProvenTest, Rating, Review, Shelf, Source, around_the_blank, flash_rounds_are_on, helper, mark,
    next_day, rating_days, shown, try_it,
};

use crate::sessions::file::SessionFile;

const ITEM: &str = "practice item";
const IS_NO_DRILL: &str = "this item is no drill";
const HAS_ANOTHER_LOOK: &str = "the item changed, so look at it again";
const ANOTHER_TEST_RUNS: &str = "another test still runs";

struct Clock {
    zone: TimeZone,
    at: Timestamp,
    drills: Drills,
}

impl Clock {
    fn of(daemon: &Daemon) -> Clock {
        Clock {
            zone: TimeZone::system(),
            at: Timestamp::now(),
            drills: Drills::of(daemon),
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

pub async fn offer(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<PracticeOfferResult, RpcError> {
    let params = PracticeOfferParams {
        session: field(params.as_ref(), "session")?,
        seen: field(params.as_ref(), "seen")?,
    };
    let session = daemon.session_file(&params.session)?;
    let is_on = flash_rounds_are_on(&daemon.settings().values);
    if !is_on || just_ships(&daemon, &session).await? {
        return Ok(PracticeOfferResult { items: 0 });
    }
    blocking(move || {
        let clock = Clock::of(&daemon);
        let items = daemon.practice().offer(&clock.now(), &params.seen);
        let items = items
            .inspect_err(|error| tracing::warn!(%error, "can't offer a flash round"))
            .map_err(disk_error)?;
        if items > 0 && leaves_out_this_flash_round(&daemon) {
            let question = Question::FlashRound;
            of_a_flash_round(&daemon, &params.session, What::NotAsked { question })?;
            return Ok(PracticeOfferResult { items: 0 });
        }
        Ok(PracticeOfferResult { items })
    })
    .await
}

pub async fn skip(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    daemon.session_file(&session)?;
    let skipped = What::Skipped {
        question: Question::FlashRound,
        debt: None,
        how: Some(HowSkipped::Skipped),
        seconds: None,
    };
    blocking(move || of_a_flash_round(&daemon, &session, skipped)).await?;
    Ok(Empty {})
}

fn of_a_flash_round(daemon: &Arc<Daemon>, session: &SessionId, what: What) -> Result<(), RpcError> {
    let event = Event::now(what).in_task(session, None);
    learner::record(daemon, None, event).map_err(disk_error)
}

async fn just_ships(daemon: &Arc<Daemon>, session: &SessionFile) -> Result<bool, RpcError> {
    if let Some(run) = daemon.runs().get(&session.session) {
        return Ok(run.learning.just_ships());
    }
    let repos: Vec<RepoId> = session.repos.iter().map(|own| own.repo.clone()).collect();
    Ok(dial_of(daemon, &repos).await? == LearningDial::Ship)
}

pub async fn quick_item(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<PracticeQuickItemResult, RpcError> {
    let params = PracticeQuickItemParams {
        seen: field(params.as_ref(), "seen")?,
    };
    blocking(move || {
        let clock = Clock::of(&daemon);
        let now = clock.now();
        let next = daemon.practice().quick_item(&now, &params.seen);
        let next = next.map_err(disk_error)?;
        Ok(PracticeQuickItemResult {
            item: next.map(|own| shown(&own, &now)),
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
        flash_round: field(params.as_ref(), "flash_round")?,
    };
    let arms_worked = !daemon.arms().working().is_empty();
    let own = named(&daemon, &params.item)?;
    let test = match &params.reply {
        PracticeReply::Gap { shown, .. } | PracticeReply::Drill { shown, .. } => {
            test_you_saw(&daemon, &params.item, &own, shown)?
        }
        _ => None,
    };
    let code = Code::of(&daemon, params.item.repo.as_ref(), &own.item).await;
    let read = blocking(move || {
        let source = code.as_ref().and_then(Code::lines);
        let marked = mark(&own.item, &params.reply, source.as_deref());
        let marked = marked.map_err(RpcError::invalid_request)?;
        let diff = match &own.item.head.source {
            Source::Error(fixed) => Some(fixed.fix.clone()),
            _ if has_changed(&own.item) => code.as_ref().and_then(Code::what_changed),
            _ => None,
        };
        Ok(Answered {
            params,
            own,
            code,
            source,
            marked,
            tried: None,
            diff,
            arms_worked,
        })
    });
    let mut answered = read.await?;
    if let (Some(test), Mark::CompareItYourself) = (test, answered.marked.mark) {
        answered.tried = try_yours(&daemon, &answered, test).await?;
    }
    let checked = check_the_words(&daemon, &answered).await;
    blocking(move || save(&daemon, answered, checked)).await
}

struct Answered {
    params: PracticeAnswerParams,
    own: Named,
    code: Option<Code>,
    source: Option<String>,
    marked: Marked,
    tried: Option<Tried>,
    diff: Option<String>,
    arms_worked: bool,
}

fn test_you_saw(
    daemon: &Daemon,
    item: &ItemRef,
    own: &Named,
    shown: &ShownGap,
) -> Result<Option<ProvenTest>, RpcError> {
    let shelf = Shelf::of(&daemon.config().home, item.repo.as_ref());
    let test = shelf.proven_tests().that_can_run(&own.name, &own.item);
    let is_the_same = own.item.head.code.as_ref() == Some(&shown.code)
        && test.as_ref().map(|test| &test.command) == shown.command.as_ref();
    if is_the_same {
        Ok(test)
    } else {
        Err(RpcError::invalid_request(HAS_ANOTHER_LOOK))
    }
}

async fn try_yours(
    daemon: &Daemon,
    answered: &Answered,
    test: ProvenTest,
) -> Result<Option<Tried>, RpcError> {
    let Answered { params, code, .. } = answered;
    let (PracticeReply::Gap { text, .. } | PracticeReply::Drill { text, .. }, Some(code)) =
        (&params.reply, code)
    else {
        return Ok(None);
    };
    let is_of_this_repo = Some(&test.repo) == params.item.repo.as_ref();
    if !is_of_this_repo || daemon.refuse_new_work().is_err() {
        return Ok(None);
    }
    let turn = daemon.practice_tries().begin(&params.item);
    let turn = turn.ok_or_else(|| RpcError::invalid_request(ANOTHER_TEST_RUNS))?;
    let stop = turn.stop.clone();
    Ok(try_it::try_it(daemon, code.folder(), test, text.clone(), stop).await)
}

pub fn stop_test(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = PracticeStopTestParams {
        item: field(params, "item")?,
    };
    daemon.practice_tries().stop(&params.item);
    Ok(Empty {})
}

async fn check_the_words(daemon: &Arc<Daemon>, answered: &Answered) -> Option<Checked> {
    let PracticeReply::Words { text } = &answered.params.reply else {
        return None;
    };
    let facts = Facts {
        item: &answered.own.item,
        code: answered.source.as_deref(),
        change: answered.diff.as_deref(),
    };
    helper::check(daemon, &facts, answered.code.as_ref(), text).await
}

fn save(
    daemon: &Arc<Daemon>,
    answered: Answered,
    checked: Option<Checked>,
) -> Result<PracticeAnswerResult, RpcError> {
    let Answered {
        params,
        own,
        marked,
        tried,
        diff,
        arms_worked,
        ..
    } = answered;
    let (mark, gap) = match (checked, &tried) {
        (Some(Checked { mark, gap, .. }), _) => (mark, gap),
        (None, Some(tried)) => (Mark::of_a_test(&params.reply, tried), None),
        (None, None) => (marked.mark, None),
    };
    let repo = params.item.repo.as_ref();
    let clock = Clock::of(daemon);
    let now = clock.now();
    let known = daemon.practice().known(repo, &own, &now);
    let is_over = has_changed(&own.item);
    let can_try_again = mark == Mark::TryAgain;
    let mut result = PracticeAnswerResult {
        verdict: match mark {
            Mark::Rated(_) => Verdict::Rated,
            Mark::Right => Verdict::Right,
            Mark::Close => Verdict::Close {
                gap: gap.unwrap_or_default(),
            },
            Mark::Wrong => Verdict::Wrong { gap },
            Mark::TryAgain => Verdict::TryAgain,
            Mark::CompareItYourself => Verdict::RateYourself {
                days: (!is_over).then(|| rating_days(known, &now)),
            },
        },
        answer: if can_try_again {
            String::new()
        } else {
            own.item.answer.clone()
        },
        right: marked.right.filter(|_| !can_try_again),
        tried,
        diff,
        comes_back: None,
    };
    let Some(rating) = mark.rating() else {
        return Ok(result);
    };
    let is_quick = params.flash_round.is_some();
    if let Some(session) = &params.flash_round {
        daemon.change_run(session, |run| {
            run.learning.flash_round_seconds += params.seconds;
        });
    }
    let review = Review {
        at: now.at,
        item: own.name.clone(),
        rating,
        seconds: params.seconds,
        arms_worked: Some(arms_worked),
        asked_in: is_quick.then_some(AskedIn::FlashRound),
    };
    daemon.practice().review(repo, review).map_err(disk_error)?;
    if is_over {
        set_state(daemon, &params.item, &own, Some(ItemState::Over))?;
    } else {
        result.comes_back = next_day(known, rating, &now);
    }
    if was_too_hard(&own.item) && rating != Rating::Again {
        set_state(daemon, &params.item, &own, None)?;
    }
    let question = if is_quick {
        Question::FlashRound
    } else {
        Question::Practice
    };
    let event = event_of(&own.item, question, mark, rating, params.seconds);
    if let Err(error) = learner::record(daemon, repo, event) {
        tracing::warn!(%error, "can't keep what a practice answer shows");
    }
    Ok(result)
}

fn was_too_hard(item: &Item) -> bool {
    item.head.state == Some(ItemState::Later)
}

fn event_of(item: &Item, question: Question, mark: Mark, rating: Rating, seconds: u32) -> Event {
    let is_right = rating != Rating::Again;
    let confidence = match mark {
        Mark::Rated(Recall::Easily) => Confidence::Certain,
        _ => Confidence::FairlySure,
    };
    let what = What::Answered(Answer {
        question,
        ability: item.head.ability,
        outcome: match rating {
            Rating::Again => Outcome::Wrong,
            Rating::Hard => Outcome::Close,
            Rating::Good | Rating::Easy => Outcome::Right,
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

pub async fn open_drill(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<PracticeOpenDrillResult, RpcError> {
    let params = PracticeOpenDrillParams {
        item: field(params.as_ref(), "item")?,
    };
    let own = named(&daemon, &params.item)?;
    let code = Code::of(&daemon, params.item.repo.as_ref(), &own.item).await;
    blocking(move || {
        let head = &own.item.head;
        let shown = head.code.as_deref().filter(|_| can_open(&own.item));
        let (Some(shown), Some(source)) = (shown, head.source.lines()) else {
            return Err(RpcError::invalid_request(IS_NO_DRILL));
        };
        let around = code
            .as_ref()
            .and_then(Code::file)
            .and_then(|(file, source)| {
                let body = Body::in_file(shown, &source, &file)?;
                Some(body.around(&file))
            });
        let around = around.or_else(|| around_the_blank(shown, source));
        let around = around.ok_or_else(|| RpcError::invalid_request(IS_NO_DRILL))?;
        let clock = Clock::of(&daemon);
        let now = clock.now();
        let known = daemon
            .practice()
            .known(params.item.repo.as_ref(), &own, &now);
        Ok(PracticeOpenDrillResult {
            comes_back_late: next_day(known, Rating::Hard, &now),
            ..around
        })
    })
    .await
}

fn can_open(item: &Item) -> bool {
    item.head.format == Format::Drill && !has_changed(item)
}

pub fn count_on_each_new_day(daemon: &Arc<Daemon>) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        let mut counted = None;
        loop {
            let today = Clock::of(&daemon).now().today();
            if counted.replace(today) != Some(today) {
                let counting = Arc::clone(&daemon);
                let _ = spawn_blocking(move || notify_changed(&counting)).await;
            }
            sleep(daemon.config().look_at_the_clock_every).await;
        }
    });
}

pub fn notify_changed(daemon: &Daemon) {
    let clock = Clock::of(daemon);
    match daemon.practice().queue(&clock.now()) {
        Ok(queue) => {
            let ready = queue.ready.len();
            daemon.notifications().practice_items_are_ready(ready);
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
