use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::learner::{Ability, HowSkipped, Question};
use tako_protocol::learning_session::Topic;
use tako_protocol::trace::{
    self as protocol, Hop, HowFound, MapFile, TaskTraceParams, TaskTraceResult, TraceNow,
    TraceReply,
};

use super::learning_run::record_about;
use super::typed_hop::{self, Typed};
use super::{MOST_FILES, TRACE, is_in};
use crate::daemon::Daemon;
use crate::learner::events::{Answer, Outcome, What};
use crate::loops::record::{RunArm, TaskRun};
use crate::loops::run::RunState;
use crate::loops::runner;
use crate::params::field;

const NOT_OPEN: &str = "This hop is closed.";
const FIND_IT_FIRST: &str = "Find this hop first, or press Esc to skip the rest.";
const NO_SUCH_FILE: &str = "This file isn't on the map.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trace {
    pub map: Map,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub over: Vec<HowFound>,
    #[serde(default)]
    pub open: OpenHop,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about_the_guess: Option<AboutTheGuess>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Map {
    pub follow: String,
    pub files: Vec<MapFile>,
    pub imports: Vec<(usize, usize)>,
    pub hops: Vec<HopToFind>,
    pub first_change: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HopToFind {
    pub file: usize,
    pub line: u32,
    pub name: String,
    pub question: String,
    pub hint: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenHop {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_a_hint: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_in: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AboutTheGuess {
    pub hop: usize,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeLeft {
    Some,
    None,
}

#[derive(Debug, PartialEq, Eq)]
enum Then {
    Stays,
    IsForTheReader,
    Records { hop: usize, what: What },
    GoesOn,
}

impl Map {
    pub fn texts(&mut self) -> Vec<&mut String> {
        let mut texts = vec![&mut self.follow, &mut self.first_change];
        texts.extend(self.files.iter_mut().map(|file| &mut file.path));
        for hop in &mut self.hops {
            texts.extend([&mut hop.name, &mut hop.question, &mut hop.hint]);
        }
        texts
    }

    pub fn file_of(&self, hop: &HopToFind) -> Option<&MapFile> {
        self.files.get(hop.file)
    }

    fn topic_with_its_hops(&self, topic: &Topic) -> Topic {
        let mut topic = topic.clone();
        let files = || self.hops.iter().filter_map(|hop| self.file_of(hop));
        let repo = topic.repo.clone();
        let repo = repo.or_else(|| files().next().map(|file| file.repo.clone()));
        for file in files().filter(|file| Some(&file.repo) == repo.as_ref()) {
            if !topic.files.contains(&file.path) {
                topic.files.push(file.path.clone());
            }
        }
        topic.files.truncate(MOST_FILES);
        Topic { repo, ..topic }
    }
}

impl Trace {
    pub fn of(map: Map) -> Trace {
        Trace {
            map,
            over: Vec::new(),
            open: OpenHop::default(),
            about_the_guess: None,
        }
    }

    pub fn has_begun(&self) -> bool {
        !self.over.is_empty()
    }

    fn open_hop(&self) -> Option<&HopToFind> {
        self.map.hops.get(self.over.len())
    }

    fn replied(
        &mut self,
        hop: usize,
        reply: TraceReply,
        seconds: u32,
        time: TimeLeft,
    ) -> Result<Then, RpcError> {
        let Some(open) = self.open_hop() else {
            return if reply == TraceReply::GoOn {
                Ok(Then::GoesOn)
            } else {
                Err(closed())
            };
        };
        if reply == TraceReply::GoOn {
            return Err(RpcError::invalid_request(FIND_IT_FIRST));
        }
        if hop != self.over.len() {
            return Err(closed());
        }
        let then = match reply {
            TraceReply::ItsHere { file } if file >= self.map.files.len() => {
                return Err(RpcError::invalid_request(NO_SUCH_FILE));
            }
            TraceReply::ItsHere { file } => self.tried(open.file, file, seconds),
            TraceReply::Words { text } => match typed_hop::read(&self.map, open, &text) {
                Some(Typed::TheOpenHop) => self.tried(open.file, open.file, seconds),
                Some(Typed::File(file)) => self.tried(open.file, file, seconds),
                None => Then::IsForTheReader,
            },
            TraceReply::Hint => {
                self.open.has_a_hint = true;
                Then::Stays
            }
            TraceReply::ShowMe => {
                let gap = What::Gap {
                    question: Question::Trace,
                    ability: Ability::Reading,
                    seconds,
                };
                self.ends(HowFound::Shown, gap)
            }
            TraceReply::Skip => {
                let skipped = What::Skipped {
                    question: Question::Trace,
                    debt: None,
                    how: Some(HowSkipped::Skipped),
                    seconds: Some(seconds),
                };
                let then = self.ends(HowFound::Shown, skipped);
                self.shows_the_rest();
                then
            }
            TraceReply::GoOn => Then::GoesOn,
        };
        if time == TimeLeft::None && matches!(then, Then::Records { .. }) {
            self.shows_the_rest();
        }
        Ok(then)
    }

    fn tried(&mut self, right: usize, file: usize, seconds: u32) -> Then {
        let OpenHop { has_a_hint, not_in } = self.open;
        let is_right = file == right;
        let (how, outcome) = match (is_right, not_in, has_a_hint) {
            (true, None, false) => (HowFound::AtOnce, Outcome::Right),
            (true, _, true) => (HowFound::WithAHint, Outcome::Close),
            (true, Some(_), false) => (HowFound::OnTheSecondTry, Outcome::Close),
            (false, Some(_), _) => (HowFound::Shown, Outcome::Wrong),
            (false, None, _) => {
                self.open.not_in = Some(file);
                return Then::Stays;
            }
        };
        let answer = Answer {
            question: Question::Trace,
            ability: Ability::Reading,
            outcome,
            confidence: None,
            seconds,
        };
        self.ends(how, What::Answered(answer))
    }

    fn ends(&mut self, how: HowFound, what: What) -> Then {
        let hop = self.over.len();
        self.over.push(how);
        self.open = OpenHop::default();
        Then::Records { hop, what }
    }

    fn shows_the_rest(&mut self) {
        self.over.resize(self.map.hops.len(), HowFound::Shown);
    }

    fn shown(&self, is_now: bool) -> protocol::Trace {
        let now = match self.open_hop() {
            Some(open) => TraceNow::Asks {
                question: open.question.clone(),
                hint: self.open.has_a_hint.then(|| open.hint.clone()),
                not_in: self.open.not_in,
            },
            None if is_now => TraceNow::Ended,
            None => TraceNow::Over,
        };
        let over = self.map.hops.iter().zip(&self.over);
        let about = self.about_the_guess.as_ref();
        protocol::Trace {
            follow: self.map.follow.clone(),
            files: self.map.files.clone(),
            imports: self.map.imports.clone(),
            hops: over
                .map(|(hop, how)| Hop {
                    file: hop.file,
                    line: hop.line,
                    name: hop.name.clone(),
                    how: *how,
                })
                .collect(),
            about_your_guess: about
                .filter(|about| about.hop < self.over.len())
                .map(|about| about.text.clone()),
            first_change: (now == TraceNow::Ended || now == TraceNow::Over)
                .then(|| self.map.first_change.clone()),
            now,
        }
    }
}

fn closed() -> RpcError {
    RpcError::invalid_request(NOT_OPEN)
}

fn of(run: &TaskRun) -> Option<&Trace> {
    run.learns.as_ref()?.trace.as_ref()
}

pub fn map_of(run: &TaskRun) -> Option<&Map> {
    of(run).map(|own| &own.map)
}

pub fn makes_the_map(run: &TaskRun, stage: &str) -> bool {
    run.learns.is_some()
        && run.run.is_up_to(TRACE)
        && run.last_stage_with_arms_before(TRACE) == Some(stage)
}

pub fn can_still_change(run: &TaskRun) -> bool {
    run.run.state == RunState::Running && of(run).is_none_or(|own| !own.has_begun())
}

pub fn keeps_the_path(run: &TaskRun, arm: &RunArm) -> bool {
    let is_going = matches!(
        run.run.state,
        RunState::Running | RunState::WaitsForYourPart
    );
    let has_hops_left = match of(run) {
        Some(own) => own.open_hop().is_some(),
        None => !is_in(run, TRACE),
    };
    is_going && makes_the_map(run, &arm.stage) && has_hops_left
}

pub fn has_no_path(run: &TaskRun) -> bool {
    is_in(run, TRACE) && of(run).is_none()
}

pub fn shown(run: &TaskRun) -> Option<protocol::Trace> {
    let has_come = is_in(run, TRACE) || run.is_past(TRACE);
    let own = of(run).filter(|own| has_come && (own.has_begun() || is_in(run, TRACE)))?;
    Some(own.shown(is_in(run, TRACE)))
}

pub fn is_set(daemon: &Daemon, run: &TaskRun, map: Map) -> bool {
    let topic = run.learns.as_ref();
    let topic = topic.map(|own| map.topic_with_its_hops(&own.topic));
    let level = topic.map_or(0, |topic| daemon.learner().level_of(&topic));
    let is_taken = daemon.change_run(&run.session, |newest| {
        let is_the_same = newest.task == run.task && can_still_change(newest);
        let own = newest.learns.as_mut().filter(|_| is_the_same)?;
        own.trace = Some(Trace::of(map));
        own.level = level;
        Some(())
    });
    is_taken.flatten().is_some()
}

pub fn whole_topic(trace: Option<&Trace>, topic: &Topic) -> Topic {
    match trace {
        Some(own) => own.map.topic_with_its_hops(topic),
        None => topic.clone(),
    }
}

pub async fn answer(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<TaskTraceResult, RpcError> {
    let params = TaskTraceParams {
        session: field(params.as_ref(), "session")?,
        task: field(params.as_ref(), "task")?,
        hop: field(params.as_ref(), "hop")?,
        reply: field(params.as_ref(), "reply")?,
        seconds: field(params.as_ref(), "seconds")?,
    };
    let replied = daemon.change_run(&params.session, |run| {
        if run.task != params.task || !is_in(run, TRACE) {
            return Err(closed());
        }
        let own = run.learns.as_mut().ok_or_else(closed)?;
        let time = if own.time.is_over(own.minutes) {
            TimeLeft::None
        } else {
            TimeLeft::Some
        };
        let then = match &mut own.trace {
            Some(trace) => trace.replied(params.hop, params.reply, params.seconds, time)?,
            None if params.reply == TraceReply::GoOn => Then::GoesOn,
            None => return Err(closed()),
        };
        if own
            .trace
            .as_ref()
            .is_some_and(|own| own.open_hop().is_none())
        {
            own.topic = whole_topic(own.trace.as_ref(), &own.topic);
        }
        Ok((run.clone(), then))
    });
    let (run, then) = replied.ok_or_else(closed)??;
    let is_an_answer = then != Then::IsForTheReader;
    match then {
        Then::Records { hop, what } => {
            let map = of(&run).map(|own| &own.map);
            let file = map.and_then(|map| map.file_of(map.hops.get(hop)?));
            if let Some(file) = file {
                record_about(&daemon, &run, file, what);
            }
        }
        Then::GoesOn => runner::goes_on_after_your_part(&daemon, &run).await?,
        Then::Stays | Then::IsForTheReader => {}
    }
    Ok(TaskTraceResult { is_an_answer })
}

#[cfg(test)]
pub mod tests {
    use tako_protocol::storage::RepoId;

    use super::*;

    const SYNC: &str = "github.com/example/sync-service";
    const API: &str = "github.com/example/api";

    pub fn map() -> Map {
        let file = |repo: &str, path: &str| MapFile {
            repo: RepoId(repo.to_string()),
            path: path.to_string(),
            lines: 80,
            you_knew_it: false,
        };
        let hop = |file, line, name: &str| HopToFind {
            file,
            line,
            name: name.to_string(),
            question: format!("Where is hop {line}?"),
            hint: format!("Look for {line}."),
        };
        Map {
            follow: "Follow a write to the database.".to_string(),
            files: vec![
                file(SYNC, "sync/client.ts"),
                file(SYNC, "index.ts"),
                file(API, "routes/sync.ts"),
                file(API, "index.ts"),
            ],
            imports: vec![(0, 1)],
            hops: vec![
                hop(0, 31, "push()"),
                hop(2, 12, "POST /sync"),
                hop(3, 7, "save()"),
            ],
            first_change: "Test two edits with the same version.".to_string(),
        }
    }

    fn here(file: usize) -> TraceReply {
        TraceReply::ItsHere { file }
    }

    fn after(replies: &[TraceReply]) -> (Trace, Option<What>) {
        let mut trace = Trace::of(map());
        let mut recorded = None;
        for reply in replies {
            let then = trace.replied(0, reply.clone(), 9, TimeLeft::Some).unwrap();
            if let Then::Records { hop, what } = then {
                assert_eq!(hop, 0);
                recorded = Some(what);
            }
        }
        (trace, recorded)
    }

    fn answered(outcome: Outcome) -> What {
        What::Answered(Answer {
            question: Question::Trace,
            ability: Ability::Reading,
            outcome,
            confidence: None,
            seconds: 9,
        })
    }

    #[test]
    fn each_way_to_end_a_hop_counts_once() {
        let hint = TraceReply::Hint;
        let gap = What::Gap {
            question: Question::Trace,
            ability: Ability::Reading,
            seconds: 9,
        };
        let cases = [
            (vec![here(0)], HowFound::AtOnce, answered(Outcome::Right)),
            (
                vec![hint.clone(), here(0)],
                HowFound::WithAHint,
                answered(Outcome::Close),
            ),
            (
                vec![here(1), here(0)],
                HowFound::OnTheSecondTry,
                answered(Outcome::Close),
            ),
            (
                vec![here(1), hint.clone(), here(0)],
                HowFound::WithAHint,
                answered(Outcome::Close),
            ),
            (
                vec![here(1), here(2)],
                HowFound::Shown,
                answered(Outcome::Wrong),
            ),
            (vec![here(1), TraceReply::ShowMe], HowFound::Shown, gap),
        ];
        for (replies, how, what) in cases {
            let (trace, recorded) = after(&replies);
            assert_eq!(trace.over, [how], "{replies:?}");
            assert_eq!(recorded, Some(what), "{replies:?}");
            assert_eq!(trace.open, OpenHop::default());
        }
    }

    #[test]
    fn a_miss_and_a_hint_stay_with_the_open_hop() {
        let (trace, recorded) = after(&[here(1), TraceReply::Hint]);
        assert_eq!(recorded, None);
        let TraceNow::Asks { hint, not_in, .. } = trace.shown(true).now else {
            panic!("the hop is closed");
        };
        assert_eq!((hint.as_deref(), not_in), (Some("Look for 31."), Some(1)));
    }

    #[test]
    fn a_skip_shows_the_rest_and_makes_no_debt() {
        let (trace, recorded) = after(&[TraceReply::Skip]);
        assert_eq!(trace.over, [HowFound::Shown; 3]);
        assert!(matches!(recorded, Some(What::Skipped { debt: None, .. })));
        assert_eq!(trace.shown(true).found(), 0);
    }

    #[test]
    fn when_the_time_is_up_only_the_open_hop_is_left() {
        let mut trace = Trace::of(map());
        let miss = trace.replied(0, here(1), 9, TimeLeft::None).unwrap();
        assert_eq!(miss, Then::Stays);
        assert!(trace.open_hop().is_some());

        trace.replied(0, here(0), 9, TimeLeft::None).unwrap();

        let shown = trace.shown(true);
        assert_eq!(shown.now, TraceNow::Ended);
        assert_eq!((shown.found(), shown.hops.len()), (1, 3));
    }

    #[test]
    fn nothing_about_a_hop_is_sent_before_it_is_over() {
        let mut trace = Trace::of(map());
        trace.about_the_guess = Some(AboutTheGuess {
            hop: 1,
            text: "It reads a version.".to_string(),
        });
        let sent = |trace: &Trace| serde_json::to_string(&trace.shown(true)).unwrap();
        for secret in ["push", "POST", "save()", "Look for", "version", "hop 12"] {
            assert!(!sent(&trace).contains(secret), "{secret}");
        }

        trace.replied(0, here(0), 9, TimeLeft::Some).unwrap();
        let after_one = sent(&trace);
        assert!(after_one.contains("push()") && after_one.contains("hop 12"));
        for secret in ["POST", "Look for", "version"] {
            assert!(!after_one.contains(secret), "{secret}");
        }

        trace.replied(1, here(2), 9, TimeLeft::Some).unwrap();
        assert!(sent(&trace).contains("It reads a version."));
    }

    #[test]
    fn only_the_open_hop_takes_an_answer() {
        let mut trace = Trace::of(map());
        let mut replied = |hop, reply| trace.replied(hop, reply, 9, TimeLeft::Some);
        assert!(replied(1, here(2)).is_err());
        assert!(replied(0, here(4)).is_err());
        assert!(replied(0, TraceReply::GoOn).is_err());
        replied(0, here(0)).unwrap();
        assert!(replied(0, here(0)).is_err());
        replied(1, TraceReply::Skip).unwrap();
        assert!(replied(3, TraceReply::Hint).is_err());
        assert_eq!(replied(3, TraceReply::GoOn).unwrap(), Then::GoesOn);
    }

    #[test]
    fn the_topic_gets_the_files_of_the_hops_in_its_own_repo() {
        let topic = |repo: Option<&str>, files: &[&str]| Topic {
            name: "How a write is saved".to_string(),
            repo: repo.map(|repo| RepoId(repo.to_string())),
            files: files.iter().map(ToString::to_string).collect(),
            concepts: Vec::new(),
        };
        let whole = |topic| map().topic_with_its_hops(&topic);
        assert_eq!(
            whole(topic(None, &[])),
            topic(Some(SYNC), &["sync/client.ts"])
        );
        assert_eq!(
            whole(topic(Some(API), &["index.ts"])),
            topic(Some(API), &["index.ts", "routes/sync.ts"])
        );
    }
}
