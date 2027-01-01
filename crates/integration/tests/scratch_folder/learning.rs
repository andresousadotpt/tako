use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::WAIT;
use tako_integration::loops::{Actor, LoopTest, call, turn};
use tako_protocol::guess::{GuessReply, TaskAnswerParams};
use tako_protocol::retro::{RetroReply, TaskRetroParams};
use tako_protocol::task::{LoopRunState, Task};

use super::FAKE_AGENT;

const SHIP: &str = "name: ship\nintent: feature\nlearning: full\nstages:\n    - stage: predict\n    - stage: write\n      arms: [writer]\n    - stage: compare\n    - stage: keep\n";
const PAGE: &str = "https://example.com/spec";
const OPENS_THE_PAGE: &str = "    - send: { sessionUpdate: tool_call, toolCallId: page-1, title: Fetch, kind: fetch, rawInput: { url: \"https://example.com/spec\" } }\n";

fn item(question: &str, source: &Value) -> String {
    let item = json!({
        "about": 1,
        "question": question,
        "answer": "A retry can send the same write twice.",
        "is_shown_in_the_source": true,
        "format": "explain",
        "ability": "understanding",
        "source": source,
    });
    call("item_add", item)
}

fn is_done(task: &Task) -> bool {
    let run = task.run.as_ref();
    run.is_some_and(|run| run.state == LoopRunState::Done)
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten();
    entries.map(|entry| entry.unwrap().path()).collect()
}

fn until_a_file_is_in(folder: &Path) -> String {
    let started = Instant::now();
    loop {
        if let Some(file) = files_in(folder).first() {
            return fs::read_to_string(file).unwrap();
        }
        assert!(started.elapsed() < WAIT, "nothing in {}", folder.display());
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn what_you_learn_with_no_folder_stays_when_the_session_goes() {
    let writes = "    - write: { path: client.ts, text: \"send(key)\\nsave(key)\\n\" }\n";
    let writer = turn(&format!("{writes}{OPENS_THE_PAGE}"), "I wrote it.");
    let code = json!({ "kind": "code", "file": "client.ts", "lines": "1-2" });
    let page = json!({ "kind": "doc", "url": PAGE, "tier": 1 });
    let scribe = turn(
        &(item("Where is the key sent?", &code) + &item("Why is there a key?", &page)),
        "Kept one.",
    );
    let coach = turn("", "Nothing to ask.");
    let actor = |name, fields, turns| Actor {
        name,
        fields,
        turns,
    };
    let actors = [
        actor("writer", "tools: [read, edit, run]", writer.as_str()),
        actor("coach", "tools: [read]", coach.as_str()),
        actor("scribe", "tools: [read]", scribe.as_str()),
    ];
    let test = LoopTest::prepare_with_no_folder(FAKE_AGENT, SHIP, &actors);
    test.arms.start("writer", "/ship Give each request a key.");
    let asked = test.until_task(|task| is_done(task) && task.open_guess().is_some());
    let app = &test.arms.app;
    let session = &test.arms.session;
    app.answer_guess(&TaskAnswerParams {
        session: session.clone(),
        task: asked.task,
        reply: GuessReply::DontKnow,
        seconds: 9,
    })
    .unwrap();
    let task = test.until_task(|task| !task.compares.is_empty());

    let home = test.home.path();
    let kept = until_a_file_is_in(&home.join("practice"));
    assert!(kept.contains("Why is there a key?"), "{kept}");
    assert_eq!(files_in(&home.join("practice")).len(), 1);

    app.close_compare(session, &task.task, &task.compares[0].compare)
        .unwrap();
    app.answer_retro(&TaskRetroParams {
        session: session.clone(),
        task: task.task.clone(),
        reply: RetroReply::Save {
            text: "That save runs twice.".to_string(),
        },
    })
    .unwrap();
    let note = until_a_file_is_in(&home.join("notes"));
    assert!(!note.contains("repo:"), "{note}");

    let events = fs::read_to_string(home.join("learner/events.jsonl")).unwrap();
    assert!(events.contains(r#""kind":"gap""#), "{events}");
    assert!(!events.contains("client.ts"), "{events}");
    assert!(files_in(&home.join("repos/folder")).is_empty());
}
