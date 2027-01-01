use tako_protocol::arm::ArmId;
use tako_protocol::guess::{AnswerWith, Guess, GuessAnswer, GuessState};
use tako_protocol::learning_session::{Ended, LearningSession, PretestScore};
use tako_protocol::storage::RepoId;
use tako_protocol::task::{Confidence, LoopRunState, RunStage, RunStageKind, RunStageState, Task};
use tako_protocol::trace::{Hop, HowFound, MapFile, Trace, TraceNow};

use crate::sample_lesson::{LessonMoment, of_an_arm, sample_lesson};

pub const GOAL: &str = "Know what happens when two devices edit the same note offline";
pub const FIRST_CHANGE: &str = "a test for two edits with the same version.";
const TOPIC: &str = "How sync conflicts are settled";
const SYNC: &str = "github.com/example/sync-service";
const API: &str = "github.com/example/api";
const STAGES: [(&str, RunStageKind); 10] = [
    ("Predict", RunStageKind::You),
    ("Read", RunStageKind::Arms),
    ("Pretest", RunStageKind::You),
    ("Trace", RunStageKind::You),
    ("Compare", RunStageKind::You),
    ("Explain", RunStageKind::You),
    ("Due", RunStageKind::You),
    ("Close", RunStageKind::You),
    ("Plan", RunStageKind::Arms),
    ("Keep", RunStageKind::Arms),
];
const READ: usize = 1;
const TRACE: usize = 3;
const HOPS: [(usize, u32, &str, &str); 4] = [
    (0, 31, "push()", "Where does a write leave the client?"),
    (4, 12, "POST /sync", "Who gets it?"),
    (5, 18, "merge()", "Where does it compare versions?"),
    (6, 7, "update notes", "What does it write?"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceMoment {
    Reads,
    Asks {
        found: Vec<HowFound>,
        hint: bool,
        not_in: Option<usize>,
        about_your_guess: bool,
    },
    Ended(Vec<HowFound>),
    NoPath,
    Done,
}

pub fn asks_after(found: &[HowFound]) -> TraceMoment {
    TraceMoment::Asks {
        found: found.to_vec(),
        hint: false,
        not_in: None,
        about_your_guess: false,
    }
}

pub fn sample_trace(moment: &TraceMoment) -> Task {
    let (now, state) = match moment {
        TraceMoment::Reads => (READ, LoopRunState::Running),
        TraceMoment::Done => (STAGES.len(), LoopRunState::Done),
        _ => (TRACE, LoopRunState::WaitsForYourPart),
    };
    let mut task = sample_lesson(LessonMoment::Close);
    task.prompt = GOAL.to_string();
    task.plan = None;
    task.retro = None;
    task.guess = Some(your_guess());
    if let Some(run) = &mut task.run {
        run.stages = stages(now);
        run.state = state;
    }
    let own = task.learning.as_mut().expect("a lesson");
    own.topic.name = TOPIC.to_string();
    own.topic.repo = Some(RepoId(SYNC.to_string()));
    own.form = None;
    if matches!(moment, TraceMoment::Reads | TraceMoment::Asks { .. }) {
        own.hidden_arms = vec![ArmId("reader-1".to_string())];
    }
    happens(moment, own);
    task
}

fn happens(moment: &TraceMoment, own: &mut LearningSession) {
    let score = PretestScore { right: 1, of: 3 };
    own.pretest_score = (*moment != TraceMoment::Reads).then_some(score);
    match moment {
        TraceMoment::Reads => {}
        TraceMoment::NoPath => own.has_no_path = true,
        TraceMoment::Asks {
            found,
            hint,
            not_in,
            about_your_guess,
        } => {
            let hint = hint.then(|| "Look at what the route calls after it reads the body.");
            let now = TraceNow::Asks {
                question: HOPS[found.len()].3.to_string(),
                hint: hint.map(str::to_string),
                not_in: *not_in,
            };
            let about = "routes/sync.ts reads a version number, not a timestamp.";
            own.trace = Some(Trace {
                about_your_guess: about_your_guess.then(|| about.to_string()),
                ..trace(found, now)
            });
        }
        TraceMoment::Ended(found) => own.trace = Some(ended(found, TraceNow::Ended)),
        TraceMoment::Done => {
            own.trace = Some(ended(&[HowFound::AtOnce; HOPS.len()], TraceNow::Over));
            own.time.seconds = 23 * 60;
            own.topic.name = "services/".to_string();
            own.ended = Some(Ended {
                level_before: 0,
                level_now: 3,
                items_made: 2,
                first_comes_back: None,
            });
        }
    }
}

fn ended(found: &[HowFound], now: TraceNow) -> Trace {
    Trace {
        about_your_guess: Some("The version number decides.".to_string()),
        first_change: Some(FIRST_CHANGE.to_string()),
        ..trace(found, now)
    }
}

fn trace(found: &[HowFound], now: TraceNow) -> Trace {
    let file = |repo: &str, path: &str, lines: usize| MapFile {
        repo: RepoId(repo.to_string()),
        path: path.to_string(),
        lines,
        you_knew_it: path == "lib/net.ts",
    };
    let hops = HOPS.iter().zip(found);
    Trace {
        follow: "Follow a write from the client to the row in the database.".to_string(),
        files: vec![
            file(SYNC, "sync/client.ts", 120),
            file(SYNC, "lib/net.ts", 64),
            file(SYNC, "sync/queue.ts", 48),
            file(SYNC, "store/notes.ts", 210),
            file(API, "routes/sync.ts", 52),
            file(API, "services/merge.ts", 84),
            file(API, "db/notes.sql", 31),
            file(API, "middleware/auth.ts", 77),
        ],
        imports: vec![(0, 1)],
        hops: hops
            .map(|((file, line, name, _), how)| Hop {
                file: *file,
                line: *line,
                name: (*name).to_string(),
                how: *how,
            })
            .collect(),
        now,
        about_your_guess: None,
        first_change: None,
    }
}

fn your_guess() -> Guess {
    Guess {
        question: "Where does a request come in?".to_string(),
        answer_with: AnswerWith::Words,
        state: GuessState::Guessed {
            answer: GuessAnswer::Words {
                text: "The last write wins, by timestamp.".to_string(),
            },
            confidence: Confidence::FairlySure,
        },
        seconds: 20,
        arms_before: Vec::new(),
        found_by: Some("Reader".to_string()),
    }
}

fn stages(now: usize) -> Vec<RunStage> {
    let stages = STAGES.iter().enumerate();
    let stages = stages.map(|(place, (name, kind))| {
        let state = match place.cmp(&now) {
            std::cmp::Ordering::Less => RunStageState::Done,
            std::cmp::Ordering::Equal => RunStageState::Now,
            std::cmp::Ordering::Greater => RunStageState::Next,
        };
        let has_the_reader = place == READ && state != RunStageState::Next;
        RunStage {
            kind: *kind,
            name: (*name).to_string(),
            arms: has_the_reader
                .then(|| of_an_arm("reader-1", "Reader"))
                .into_iter()
                .collect(),
            state,
        }
    });
    stages.collect()
}
