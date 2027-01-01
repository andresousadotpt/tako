use serde_json::{Value, json};
use tako_protocol::client::CallError;
use tako_protocol::learning_session::{Learn, Pretest, PretestReply, TaskPretestParams, Topic};
use tako_protocol::task::{Confidence, LoopRunState, Task};
use tako_protocol::types::Empty;

use crate::loops::{Actor, LoopTest, call, turn};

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

pub fn learn(test: &LoopTest, files: &[&str]) {
    let topic = Topic {
        name: TOPIC.to_string(),
        repo: None,
        files: files.iter().map(ToString::to_string).collect(),
        concepts: Vec::new(),
    };
    let mut params = test.arms.params(None, "reader", "");
    params.learn = Some(Learn {
        topic,
        why: None,
        minutes: 50,
    });
    test.arms.app.start_arm(&params).unwrap();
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
