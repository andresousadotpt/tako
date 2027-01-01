use serde_json::{Value, json};
use tako_protocol::arm::ArmStartParams;
use tako_protocol::blank::{BlankReply, TaskBlankParams};
use tako_protocol::client::CallError;
use tako_protocol::explain::{ExplainBack, ExplainReply, ExplainState, TaskExplainParams};
use tako_protocol::learning_session::{
    Learn, Pretest, PretestReply, TaskPretestParams, TaskTimeParams, TimeReply, Topic,
};
use tako_protocol::retro::{Retro, RetroReply, TaskRetroParams};
use tako_protocol::storage::RepoId;
use tako_protocol::task::{Confidence, LoopRunState, Task};
use tako_protocol::types::Empty;

use crate::loops::{Actor, LoopTest, call, turn};
use crate::terminals::wait_until;

pub const STAGES: &str = "stages:\n    - stage: read\n      arms: [reader]\n    - stage: pretest\n    - gate: plan\n    - stage: write\n      arms: [writer]\n    - stage: explain\n    - stage: due\n    - stage: close\n    - stage: keep\n";
pub const TOPIC: &str = "How the retry sends a key";
pub const SECOND: &str = "Keys live for 24 hours.";
pub const LOOK_FOR: &str = "who makes the key, and when";

pub fn learning() -> String {
    format!("name: ship\nintent: learning\nlearning: full\n{STAGES}")
}

fn question(text: &str, answer: &str, source: &Value) -> Value {
    let mut question = json!({
        "text": text,
        "ability": "understanding",
        "choices": ["Saved twice", "Saved once, by its key", "The client drops it"],
        "right": 2,
        "answer": answer,
    });
    for (name, value) in source.as_object().unwrap() {
        question[name] = value.clone();
    }
    question
}

pub fn asks(source: &Value) -> String {
    let asked = json!({
        "concepts": ["idempotency"],
        "look_for": LOOK_FOR,
        "questions": [
            question("What happens to a second write?", "The server sees the same key.", source),
            question("How long does a key live?", SECOND, source),
        ],
    });
    turn(&call("pretest_ask", asked), "I asked.")
}

pub fn in_the_readme() -> Value {
    json!({ "path": "README.md", "line": 1 })
}

pub fn actors<'a>(reader: &'a str, writer: &'a str, coach: &'a str) -> [Actor<'a>; 3] {
    let actor = |name, fields, turns| Actor {
        name,
        fields,
        turns,
    };
    [
        actor("reader", "tools: [read, web]", reader),
        actor("writer", "tools: [read, edit]", writer),
        actor("coach", "tools: [read]", coach),
    ]
}

pub fn finds_the_idea() -> String {
    turn("", "A retry sends the key again.")
}

pub fn repo_of(test: &LoopTest) -> RepoId {
    let first = || test.arms.app.list_repos().unwrap().repos.into_iter().next();
    wait_until("the repo has an ID", || first().is_some());
    first().unwrap().repo
}

pub fn about(test: &LoopTest, name: &str, files: &[&str]) -> ArmStartParams {
    let topic = Topic {
        name: name.to_string(),
        repo: (!files.is_empty()).then(|| repo_of(test)),
        files: files.iter().map(ToString::to_string).collect(),
        concepts: Vec::new(),
    };
    let mut params = test.arms.params(None, "reader", "");
    params.learn = Some(Learn {
        topic,
        why: None,
        minutes: 50,
    });
    params
}

pub fn learn_about(test: &LoopTest, name: &str, files: &[&str]) {
    let params = about(test, name, files);
    test.arms.app.start_arm(&params).unwrap();
}

pub fn learn(test: &LoopTest, files: &[&str]) {
    learn_about(test, TOPIC, files);
}

pub fn until_pretest(test: &LoopTest, is_so: impl Fn(&Pretest) -> bool) -> Task {
    test.until_task(|task| task.pretest().is_some_and(&is_so))
}

pub fn is_asked(pretest: &Pretest) -> bool {
    matches!(pretest, Pretest::Asks { .. })
}

pub fn is_in(task: &Task, state: &LoopRunState) -> bool {
    task.run.as_ref().is_some_and(|run| run.state == *state)
}

pub fn reply(test: &LoopTest, reply: PretestReply) -> Result<Empty, CallError> {
    test.arms.app.answer_pretest(&TaskPretestParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply,
        seconds: 7,
    })
}

pub fn with_no_part(test: &LoopTest) {
    reply(test, PretestReply::Skip).unwrap();
    let waits = test.until_task(|task| is_in(task, &LoopRunState::WaitsForGo));
    let revision = waits.plan.unwrap().revision;
    let app = &test.arms.app;
    app.start_task(&test.arms.session, &waits.task, revision)
        .unwrap();
    test.until_task(|task| {
        let learning = task.learning.as_ref();
        learning.is_some_and(|own| own.has_no_part_for_you)
            && is_in(task, &LoopRunState::WaitsForYourPart)
    });
    test.arms
        .app
        .answer_blank(&TaskBlankParams {
            session: test.arms.session.clone(),
            task: test.task().task,
            reply: BlankReply::GoOn,
        })
        .unwrap();
}

pub fn explains(test: &LoopTest, reply: ExplainReply) -> Result<Empty, CallError> {
    test.arms.app.explain_back(&TaskExplainParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply,
        seconds: 14,
    })
}

pub fn until_explain(test: &LoopTest, is_so: impl Fn(&ExplainState) -> bool) -> ExplainBack {
    let is_so = |task: &Task| {
        let explain = task.explain.as_ref();
        explain.is_some_and(|own| is_so(&own.state))
    };
    test.until_task(is_so).explain.unwrap()
}

pub fn until_the_idea(test: &LoopTest) -> ExplainBack {
    let explain = until_explain(test, |state| *state == ExplainState::Open);
    test.until_task(|task| is_in(task, &LoopRunState::WaitsForYourPart));
    explain
}

pub fn uses_time(test: &LoopTest, reply: TimeReply) {
    let params = TaskTimeParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply,
    };
    test.arms.app.use_learning_time(&params).unwrap();
}

pub fn closes(test: &LoopTest, reply: RetroReply) -> Result<Empty, CallError> {
    test.arms.app.answer_retro(&TaskRetroParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply,
    })
}

pub fn until_the_close(test: &LoopTest) -> Task {
    test.until_task(|task| task.retro == Some(Retro::Open))
}

pub fn until_done(test: &LoopTest) -> Task {
    test.until_task(|task| is_in(task, &LoopRunState::Done))
}

pub fn skips_to_the_end(test: &LoopTest) {
    until_the_idea(test);
    explains(test, ExplainReply::Skip).unwrap();
    until_the_close(test);
    closes(test, RetroReply::Skip).unwrap();
    until_done(test);
}

pub fn pick(question: usize, choice: usize) -> PretestReply {
    PretestReply::Pick {
        question,
        choice,
        confidence: Confidence::FairlySure,
    }
}

pub fn right_choice(task: &Task) -> usize {
    let Some(Pretest::Asks { choices, .. }) = task.pretest() else {
        panic!("no question is open: {task:?}");
    };
    let right = choices
        .iter()
        .position(|own| own == "Saved once, by its key");
    right.unwrap()
}
