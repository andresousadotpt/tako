use tako_protocol::arm::ArmId;
use tako_protocol::blank::{Blank, BlankCheck, BlankState, Versions};
use tako_protocol::explain::{ExplainBack, ExplainState, LineOfCode};
use tako_protocol::learner::Question;
use tako_protocol::learning_session::{
    ClearedSkip, DueItem, Ended, Form, LearningSession, Pretest, PretestAnswer, ShownAt, TimeUsed,
    Topic, YouSaid,
};
use tako_protocol::practice::PracticeItem;
use tako_protocol::retro::Retro;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{
    LoopRunState, LoopStopped, PlanState, RunStage, RunStageArm, RunStageArmState, RunStageKind,
    RunStageState, Task,
};

use crate::sample_blank::sample_blank;
use crate::sample_loop::{LoopMoment, sample_loop};

pub const LESSON: &str = "How the retry sends a key";
const SYNC: &str = "github.com/example/sync-service";
const STAGES: [&str; 8] = [
    "Read", "Pretest", "You", "Write", "Explain", "Due", "Close", "Keep",
];
const READ: usize = 0;
const PRETEST: usize = 1;
const PLAN: usize = 2;
const WRITE: usize = 3;
const EXPLAIN: usize = 4;
const DUE: usize = 5;
const CLOSE: usize = 6;
const KEEP: usize = 7;

#[derive(Debug, Clone, PartialEq)]
pub enum LessonMoment {
    Reads,
    HasNoSource,
    HasNoQuestions,
    Asks,
    ShowsTheAnswers,
    Plan(Form),
    YourPart {
        state: BlankState,
        versions: Option<Versions>,
    },
    HasNoPart,
    Explain(ExplainState),
    Right,
    DueItems(Vec<DueItem>),
    Close,
    Done,
}

pub fn sample_lesson(moment: LessonMoment) -> Task {
    let (now, state) = place_of(&moment);
    let mut task = sample_loop(LoopMoment::Running);
    task.prompt = LESSON.to_string();
    if let Some(run) = &mut task.run {
        run.stages = stages(now);
        run.state = state;
    }
    if let Some(plan) = &mut task.plan {
        plan.steps.clear();
        plan.by = None;
        plan.loop_choice.runs = "learning".to_string();
        plan.state = match now {
            READ | PRETEST => PlanState::Writing,
            PLAN => PlanState::Waiting,
            _ => PlanState::Approved,
        };
    }
    let mut own = LearningSession {
        topic: Topic {
            name: LESSON.to_string(),
            repo: Some(RepoId(SYNC.to_string())),
            files: vec!["routes/sync.ts".to_string()],
            concepts: vec!["idempotency".to_string()],
        },
        minutes: 25,
        hidden_arms: Vec::new(),
        pretest: None,
        form: Some(Form::ExampleFirst),
        has_no_part_for_you: false,
        pretest_score: None,
        has_no_path: false,
        trace: None,
        time: TimeUsed::default(),
        cleared: Vec::new(),
        due: None,
        ended: None,
    };
    happens(moment, &mut task, &mut own);
    task.learning = Some(own);
    task
}

pub fn sample_line_of_code(path: &str, line: u32) -> LineOfCode {
    LineOfCode {
        repo: RepoId(SYNC.to_string()),
        path: path.to_string(),
        line,
    }
}

pub fn sample_due_item(item: PracticeItem, was_too_hard: bool) -> DueItem {
    DueItem { item, was_too_hard }
}

pub fn sample_versions() -> Versions {
    let yours = "async function retry(fn) {\n  for (let i = 0; i < 3; i++) {\n    try { return await fn() }\n    catch { await sleep(200) }\n  }\n}\n";
    let writers = "async function retry(fn) {\n  for (let i = 0; ; i++) {\n    try { return await fn() }\n    catch (e) { if (i > 1) throw e\n      await sleep(200 * 2 ** i) }\n  }\n}\n";
    Versions {
        yours: Some(yours.to_string()),
        writers: writers.to_string(),
    }
}

pub fn sample_check(is_right: bool, why: &str) -> BlankState {
    BlankState::Done {
        check: Some(BlankCheck {
            is_right,
            why: why.to_string(),
            at: (!is_right).then(|| sample_line_of_code("lib/net.ts", 18)),
        }),
    }
}

fn place_of(moment: &LessonMoment) -> (usize, LoopRunState) {
    let waits = LoopRunState::WaitsForYourPart;
    match moment {
        LessonMoment::Reads => (READ, LoopRunState::Running),
        LessonMoment::HasNoSource => {
            let why = LoopStopped::NoSource;
            (READ, LoopRunState::Stopped { why })
        }
        LessonMoment::HasNoQuestions | LessonMoment::Asks | LessonMoment::ShowsTheAnswers => {
            (PRETEST, waits)
        }
        LessonMoment::Plan(_) => (PLAN, LoopRunState::WaitsForGo),
        LessonMoment::YourPart { .. } | LessonMoment::HasNoPart => (WRITE, waits),
        LessonMoment::Explain(_) => (EXPLAIN, waits),
        LessonMoment::Right | LessonMoment::DueItems(_) => (DUE, waits),
        LessonMoment::Close => (CLOSE, waits),
        LessonMoment::Done => (STAGES.len(), LoopRunState::Done),
    }
}

fn happens(moment: LessonMoment, task: &mut Task, own: &mut LearningSession) {
    match moment {
        LessonMoment::Reads => own.pretest = Some(Pretest::Coming),
        LessonMoment::HasNoSource | LessonMoment::Close => {}
        LessonMoment::HasNoQuestions => own.pretest = Some(Pretest::NotReady),
        LessonMoment::Asks => own.pretest = Some(asks()),
        LessonMoment::ShowsTheAnswers => own.pretest = Some(answers()),
        LessonMoment::Plan(form) => own.form = Some(form),
        LessonMoment::YourPart { state, versions } => {
            task.blank = Some(Blank {
                state,
                versions,
                ..sample_blank()
            });
        }
        LessonMoment::HasNoPart => own.has_no_part_for_you = true,
        LessonMoment::Explain(state) => task.explain = Some(explain(state)),
        LessonMoment::Right => {
            task.explain = Some(explain(right()));
            own.cleared = vec![ClearedSkip {
                question: Question::Guess,
                about: Some("lib/cache.ts".to_string()),
            }];
            own.due = Some(Vec::new());
        }
        LessonMoment::DueItems(items) => own.due = Some(items),
        LessonMoment::Done => {
            own.time.seconds = 23 * 60;
            own.topic.name = "Retries".to_string();
            own.ended = Some(Ended {
                level_before: 3,
                level_now: 4,
                items_made: 2,
                first_comes_back: Some("2027-01-08".to_string()),
            });
        }
    }
    if matches!(
        task.run.as_ref().map(|run| &run.stages[CLOSE].state),
        Some(RunStageState::Now)
    ) {
        task.retro = Some(Retro::Open);
    }
}

fn right() -> ExplainState {
    ExplainState::Right {
        why: "Only the client knows it is the same write.".to_string(),
        at: None,
    }
}

fn explain(state: ExplainState) -> ExplainBack {
    ExplainBack {
        question: "Why does the client make the key, and not the server?".to_string(),
        about: None,
        reasons: Vec::new(),
        state,
        seconds: 40,
    }
}

fn asks() -> Pretest {
    let choices = [
        "The server saves it twice",
        "The server sees the same key, and saves it once",
        "The client drops the second one",
    ];
    Pretest::Asks {
        question: 0,
        of: 3,
        text: "A retry sends the same write again. What happens?".to_string(),
        choices: choices.map(str::to_string).to_vec(),
    }
}

fn answers() -> Pretest {
    let answer = |you, answer: &str, path, line| PretestAnswer {
        you,
        answer: answer.to_string(),
        at: ShownAt::Code(sample_line_of_code(path, line)),
    };
    Pretest::Shows {
        answers: vec![
            answer(
                YouSaid::Right,
                "The server sees the same key.",
                "routes/sync.ts",
                41,
            ),
            answer(
                YouSaid::Wrong,
                "The key is made on the client, once.",
                "sync/client.ts",
                12,
            ),
            answer(
                YouSaid::DontKnow,
                "keys live for 24 hours.",
                "routes/sync.ts",
                57,
            ),
        ],
        look_for: "who makes the key, and when.".to_string(),
    }
}

fn stages(now: usize) -> Vec<RunStage> {
    let stages = STAGES.iter().enumerate().map(|(place, name)| {
        let state = match place.cmp(&now) {
            std::cmp::Ordering::Less => RunStageState::Done,
            std::cmp::Ordering::Equal => RunStageState::Now,
            std::cmp::Ordering::Greater => RunStageState::Next,
        };
        let arm = match place {
            READ => Some(("researcher-1", "Researcher")),
            WRITE => Some(("writer-1", "Writer")),
            _ => None,
        };
        let arm = arm.filter(|_| state != RunStageState::Next);
        RunStage {
            kind: if matches!(place, READ | WRITE | KEEP) {
                RunStageKind::Arms
            } else {
                RunStageKind::You
            },
            name: (*name).to_string(),
            arms: arm
                .map(|(id, name)| of_an_arm(id, name))
                .into_iter()
                .collect(),
            state,
        }
    });
    stages.collect()
}

pub fn of_an_arm(id: &str, name: &str) -> RunStageArm {
    RunStageArm {
        arm: ArmId(id.to_string()),
        name: name.to_string(),
        repo: RepoId(SYNC.to_string()),
        step: None,
        state: RunStageArmState::Done,
        handed_over_no_decisions: false,
    }
}
