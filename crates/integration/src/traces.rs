use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use tako_protocol::client::CallError;
use tako_protocol::guess::{GuessAnswer, GuessReply, TaskAnswerParams};
use tako_protocol::learning_session::{LearningSession, PretestReply};
use tako_protocol::task::{Confidence, LoopRunState, Task};
use tako_protocol::trace::{TaskTraceParams, TaskTraceResult, Trace, TraceReply};

use crate::git::{git, new_repo};
use crate::lessons::{is_in, reply};
use crate::loops::{LoopTest, call, turn};

pub const EXPLORE: &str = "name: ship\nintent: explore\nstages:\n    - stage: predict\n      question: Where does a request come in?\n    - stage: read\n      arms: [reader]\n    - stage: pretest\n    - stage: trace\n    - stage: compare\n    - stage: explain\n    - stage: due\n    - stage: close\n    - stage: plan\n      arms: [splitter]\n    - stage: keep\n";
pub const GOAL: &str = "/ship Explore what happens when two devices edit a note";
pub const FIRST_CHANGE: &str = "Test two edits with the same version.";

const SYNC: [(&str, &str); 3] = [
    (
        "sync/client.ts",
        "import { send } from '../lib/net'\nexport function push() {\n  send('/sync')\n}\n",
    ),
    ("lib/net.ts", "export const send = fetch\n"),
    ("sync/queue.ts", "export const queue = []\n"),
];
const API: [(&str, &str); 3] = [
    (
        "routes/sync.ts",
        "import './merge'\nrouter.post('/sync', merge)\n",
    ),
    ("services/merge.ts", "export function merge() {}\n"),
    ("db/notes.sql", "update notes set text = $1;\n"),
];

fn repo_named(name: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = new_repo();
    let folder = repo.path();
    let origin = format!("https://github.com/example/{name}.git");
    git(folder, &["config", "remote.origin.url", &origin]);
    for (path, text) in files {
        write(&folder.join(path), text);
    }
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--quiet", "--message", "add the code"]);
    repo
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn sync_service() -> tempfile::TempDir {
    repo_named("sync-service", &SYNC)
}

pub fn api() -> tempfile::TempDir {
    repo_named("api", &API)
}

fn hop(repo: &str, path: &str, line: u32, name: &str, question: &str) -> Value {
    json!({
        "repo": repo, "path": path, "line": line, "name": name,
        "question": question, "hint": format!("How to look for it: {question}"),
    })
}

pub fn the_map() -> Value {
    let file = |repo: &str, path: &str| json!({ "repo": repo, "path": path });
    json!({
        "follow": "Follow a write from the client to the database.",
        "files": [
            file("sync-service", "sync/client.ts"),
            file("sync-service", "lib/net.ts"),
            file("sync-service", "sync/queue.ts"),
            file("api", "routes/sync.ts"),
            file("api", "services/merge.ts"),
            file("api", "db/notes.sql"),
        ],
        "hops": [
            hop("sync-service", "sync/client.ts", 2, "push()", "Where does a write start?"),
            hop("api", "routes/sync.ts", 2, "POST /sync", "Who gets it?"),
            hop("api", "services/merge.ts", 1, "merge()", "Where are two versions compared?"),
            hop("api", "db/notes.sql", 1, "update notes", "What is saved?"),
        ],
        "first_change": FIRST_CHANGE,
    })
}

pub fn makes_the_map() -> String {
    turn(
        &call("map_set", the_map()),
        "A write goes through two repos.",
    )
}

pub fn guesses(test: &LoopTest, text: &str) {
    let task = test.until_task(|task| task.open_guess().is_some());
    let answer = GuessAnswer::Words {
        text: text.to_string(),
    };
    let confidence = Confidence::FairlySure;
    test.arms
        .app
        .answer_guess(&TaskAnswerParams {
            session: test.arms.session.clone(),
            task: task.task,
            reply: GuessReply::Guess { answer, confidence },
            seconds: 9,
        })
        .unwrap();
}

pub fn learning_of(task: &Task) -> &LearningSession {
    task.learning
        .as_ref()
        .expect("this isn't a learning session")
}

pub fn until_the_trace(test: &LoopTest) -> Trace {
    test.until_task(|task| task.pretest().is_some_and(|own| !own.is_coming()));
    reply(test, PretestReply::Skip).unwrap();
    let task = test.until_task(|task| task.trace().is_some_and(Trace::asks));
    assert!(is_in(&task, &LoopRunState::WaitsForYourPart));
    task.trace().unwrap().clone()
}

pub fn says(test: &LoopTest, hop: usize, reply: TraceReply) -> Result<TaskTraceResult, CallError> {
    test.arms.app.answer_trace(&TaskTraceParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        hop,
        reply,
        seconds: 12,
    })
}

pub fn finds(test: &LoopTest, hop: usize, file: usize) -> Trace {
    says(test, hop, TraceReply::ItsHere { file }).unwrap();
    test.task().trace().unwrap().clone()
}
