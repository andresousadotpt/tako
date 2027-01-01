use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};
use tako_integration::arms::rpc_error;
use tako_integration::git::git;
use tako_integration::lessons::{
    TOPIC, actors, asks, closes, explains, finds_the_idea, in_the_readme, is_asked, is_in, learn,
    learning, pick, reply, repo_of, right_choice, until_done, until_explain, until_pretest,
    until_the_close, until_the_idea, uses_time, with_no_part,
};
use tako_integration::loops::{Actor, LoopTest, call, turn};
use tako_integration::terminals::wait_until;
use tako_protocol::client::CallError;
use tako_protocol::explain::{ExplainReply, ExplainState};
use tako_protocol::learner::Question;
use tako_protocol::learning_session::{
    ClearedSkip, DueItem, LearningSuggestParams, PretestReply, TaskDueParams, TimeReply,
};
use tako_protocol::practice::{PracticeAnswerParams, PracticeReply, Recall};
use tako_protocol::retro::RetroReply;
use tako_protocol::storage::SettingsSetParams;
use tako_protocol::task::{LoopRunState, Task};
use tako_protocol::types::Empty;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";
const IDEA: &str = "Why does the client make the key?";
const SENTENCE: &str = "The client sends the same key again.";
const UNCLEAR: &str = "Who deletes the old keys?";
const TOO_HARD: &str = "what-a-key-is";
const OTHER: &str = "what-oauth-is";
const MADE: &str = "made: { at: 2026-12-01T10:00:00Z, by: scribe, from: new, session: s, task: task-1, arm: scribe-1 }";

fn asks_the_idea() -> String {
    let asked = json!({ "text": IDEA, "ability": "understanding" });
    turn(&call("question_ask", asked), "I asked.")
}

fn checks(is_right: bool) -> String {
    let checked = json!({ "right": is_right, "why": "The server must see one key twice." });
    turn(&call("answer_check", checked), "I checked it.")
}

fn start_with(coach: &str, before: impl Fn(&LoopTest)) -> LoopTest {
    let coach = asks(&in_the_readme()) + coach;
    let (reader, writer) = (finds_the_idea(), turn("", "Nothing to leave."));
    let test = LoopTest::prepare(FAKE_AGENT, &learning(), &actors(&reader, &writer, &coach));
    before(&test);
    learn(&test, &["README.md"]);
    until_pretest(&test, is_asked);
    test
}

fn until_explaining(coach: &str) -> LoopTest {
    let test = start_with(coach, |_| {});
    with_no_part(&test);
    until_the_idea(&test);
    test
}

fn check(test: &LoopTest) {
    let text = SENTENCE.to_string();
    explains(test, ExplainReply::Check { text }).unwrap();
}

fn owes_a_guess(test: &LoopTest) {
    let skipped = json!({
        "at": "2026-12-20T10:00:00Z",
        "kind": "skipped",
        "question": "guess",
        "debt": "about-the-readme",
        "how": "peeked",
        "files": ["README.md"],
    });
    let folder = test.home.path().join("repos").join(&repo_of(test).0);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("events.jsonl"), format!("{skipped}\n")).unwrap();
    wait_until("takod reads the skip", || debts(test) == 1);
}

fn debts(test: &LoopTest) -> usize {
    test.arms.app.learner_debt().unwrap().skipped.len()
}

fn item_file(test: &LoopTest, name: &str) -> PathBuf {
    let folder = test.home.path().join("practice");
    folder.join(format!("{name}.md"))
}

fn has_an_item(test: &LoopTest, name: &str, fields: &str) {
    let file = item_file(test, name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = format!(
        "---\nformat: flashcard\nsource: {{ doc: https://example.com/spec, tier: 1 }}\n{fields}\nability: reading\n{MADE}\n---\n\nWhat is it?\n\n## Answer\n\nIt names a write.\n"
    );
    fs::write(file, text).unwrap();
}

fn has_two_items(test: &LoopTest) {
    has_an_item(test, TOO_HARD, "state: later\nconcepts: [\"idempotency\"]");
    has_an_item(test, OTHER, "concepts: [\"OAuth\"]");
}

fn until_due(test: &LoopTest) -> Vec<DueItem> {
    let due = |task: &Task| task.learning.as_ref().and_then(|own| own.due.clone());
    due(&test.until_task(|task| due(task).is_some())).unwrap()
}

fn ends_the_items(test: &LoopTest) -> Result<Empty, CallError> {
    test.arms.app.end_due_items(&TaskDueParams {
        session: test.arms.session.clone(),
        task: test.task().task,
    })
}

fn about_the_idea(test: &LoopTest) -> Vec<Value> {
    let events = test.learner_events();
    let events = events
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap());
    events
        .filter(|event| event["question"] == "explain_back")
        .collect()
}

fn saves(test: &LoopTest) {
    until_the_close(test);
    let text = UNCLEAR.to_string();
    closes(test, RetroReply::Save { text }).unwrap();
}

fn pointers(test: &LoopTest) -> Value {
    let file = test.home.path().join("learner/unclear.json");
    serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
}

#[test]
fn a_right_explain_back_clears_debt_and_the_items_and_the_close_follow() {
    let coach = asks_the_idea() + &checks(false) + &checks(true);
    let test = start_with(&coach, |test| {
        owes_a_guess(test);
        has_two_items(test);
    });
    with_no_part(&test);

    let asked = until_the_idea(&test);
    assert_eq!(asked.question, IDEA);
    assert!(test.prompts("coach")[1].contains(TOPIC));
    check(&test);
    let gap = |state: &ExplainState| matches!(state, ExplainState::OneGap { .. });
    until_explain(&test, gap);
    assert!(about_the_idea(&test).is_empty());
    assert!(ends_the_items(&test).is_err());
    check(&test);
    until_explain(&test, |state| matches!(state, ExplainState::Right { .. }));

    let due = until_due(&test);
    let found: Vec<(&str, bool)> = due
        .iter()
        .map(|own| (own.item.item.name.as_str(), own.was_too_hard))
        .collect();
    assert_eq!(found, [(TOO_HARD, true), (OTHER, false)]);
    let events = about_the_idea(&test);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["outcome"], "close");
    assert_eq!(debts(&test), 0);
    let skip = ClearedSkip {
        question: Question::Guess,
        about: Some("README.md".to_string()),
    };
    assert_eq!(test.task().learning.unwrap().cleared, [skip]);

    test.arms
        .app
        .practice_answer(&PracticeAnswerParams {
            item: due[0].item.item.clone(),
            reply: PracticeReply::Rated {
                recall: Recall::WithEffort,
            },
            seconds: 5,
            flash_round: None,
        })
        .unwrap();
    let item = fs::read_to_string(item_file(&test, TOO_HARD)).unwrap();
    assert!(!item.contains("state:"), "{item}");
    ends_the_items(&test).unwrap();
    saves(&test);

    let task = until_done(&test);
    wait_until("the session says how it ended", || {
        test.task().learning.unwrap().ended.is_some()
    });
    let ended = test.task().learning.unwrap().ended.unwrap();
    assert!(ended.level_now >= ended.level_before, "{task:?}");
    let pointer = &pointers(&test)[0];
    assert_eq!(pointer["repo"], repo_of(&test).0);
    assert_eq!(pointer["files"], json!(["README.md"]));
    assert_eq!(pointer["concepts"], json!(["idempotency"]));
    let params = LearningSuggestParams {
        session: test.arms.session.clone(),
        path: None,
    };
    let rows = test.arms.app.suggest_learning(&params).unwrap().rows;
    assert_eq!(rows[0].topic.name, UNCLEAR);
}

#[test]
fn an_item_whose_code_is_gone_stays_out_of_the_session() {
    let coach = asks_the_idea() + &checks(true);
    let test = start_with(&coach, |test| {
        let folder = test.repo.path();
        fs::write(folder.join("gone.ts"), "send(key)\n").unwrap();
        git(folder, &["add", "--all"]);
        git(folder, &["commit", "--quiet", "--message", "Add gone.ts"]);
        let commit = git(folder, &["rev-parse", "HEAD"]);
        let items = test.home.path().join("repos").join(&repo_of(test).0);
        let items = items.join("practice");
        fs::create_dir_all(&items).unwrap();
        for (name, file) in [("still-there", "README.md"), ("gone", "gone.ts")] {
            let text = format!(
                "---\nformat: explain\nsource: {{ code: {file}, lines: 1-1, hash: 26539d5e7d8a9a8b, commit: \"{}\" }}\nstate: later\nconcepts: [\"idempotency\"]\nability: reading\n{MADE}\n---\n\nWhy?\n\n## Answer\n\nIt names a write.\n",
                commit.trim()
            );
            fs::write(items.join(format!("{name}.md")), text).unwrap();
        }
        fs::remove_file(folder.join("gone.ts")).unwrap();
        git(folder, &["add", "--all"]);
        git(
            folder,
            &["commit", "--quiet", "--message", "Remove gone.ts"],
        );
    });
    with_no_part(&test);
    until_the_idea(&test);
    check(&test);

    let due = until_due(&test);

    let names: Vec<&str> = due.iter().map(|own| own.item.item.name.as_str()).collect();
    assert_eq!(names, ["still-there"]);
}

#[test]
fn a_skipped_explain_back_makes_no_debt_and_clears_none() {
    let test = start_with(&asks_the_idea(), owes_a_guess);
    with_no_part(&test);
    until_the_idea(&test);

    explains(&test, ExplainReply::Skip).unwrap();

    until_the_close(&test);
    let skipped = ExplainState::Skipped { text: None };
    assert_eq!(test.task().explain.unwrap().state, skipped);
    let events = about_the_idea(&test);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["debt"], Value::Null);
    assert_eq!(debts(&test), 1);
    closes(&test, RetroReply::Skip).unwrap();
    until_done(&test);
    assert!(!test.home.path().join("learner/unclear.json").exists());
}

#[test]
fn a_gap_you_leave_counts_as_wrong_and_makes_no_debt() {
    let test = until_explaining(&(asks_the_idea() + &checks(false)));
    check(&test);
    until_explain(&test, |state| matches!(state, ExplainState::OneGap { .. }));

    explains(&test, ExplainReply::Skip).unwrap();

    until_the_close(&test);
    let events = about_the_idea(&test);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["outcome"], "wrong");
    assert_eq!(debts(&test), 0);
}

#[test]
fn a_sentence_that_nobody_checked_counts_for_nothing_until_you_try_again() {
    let coach = asks_the_idea() + &turn("", "I can't tell.") + &checks(true);
    let test = until_explaining(&coach);

    check(&test);
    let isnt_checked = |state: &ExplainState| matches!(state, ExplainState::NotChecked { .. });
    until_explain(&test, isnt_checked);
    assert!(about_the_idea(&test).is_empty());

    check(&test);
    until_explain(&test, |state| matches!(state, ExplainState::Right { .. }));
    assert!(until_due(&test).is_empty());
    assert_eq!(about_the_idea(&test)[0]["outcome"], "right");
}

#[test]
fn a_restart_while_the_coach_checks_leaves_your_sentence_not_checked() {
    let test = until_explaining(&(asks_the_idea() + HANGS));
    check(&test);
    until_explain(&test, |state| {
        matches!(state, ExplainState::Checking { .. })
    });

    let test = test.restart_takod("coach", "");

    until_explain(&test, |state| {
        matches!(state, ExplainState::NotChecked { .. })
    });
    explains(&test, ExplainReply::Skip).unwrap();
    until_the_close(&test);
    assert!(about_the_idea(&test).is_empty());
}

#[test]
fn with_no_question_from_the_coach_you_still_explain_the_idea() {
    let test = start_with(&turn("", "Nothing to ask."), |_| {});
    with_no_part(&test);

    let asked = until_the_idea(&test);

    assert!(asked.question.contains("in one or two sentences"));
}

#[test]
fn when_the_time_is_over_only_the_close_is_left_with_no_part_done() {
    let test = start_with("", has_two_items);
    uses_time(&test, TimeReply::Used { seconds: 3000 });
    assert!(is_asked(test.task().pretest().unwrap()));
    for question in 0..2 {
        reply(&test, pick(question, right_choice(&test.task()))).unwrap();
    }

    reply(&test, PretestReply::GoOn).unwrap();

    until_the_close(&test);
    assert!(test.prompts("writer").is_empty());
    assert_eq!(test.task().explain, None);
}

#[test]
fn keep_going_turns_the_limit_off() {
    let test = start_with("", |_| {});
    uses_time(&test, TimeReply::Used { seconds: 3000 });
    uses_time(&test, TimeReply::KeepGoing);
    uses_time(&test, TimeReply::Used { seconds: 60 });

    reply(&test, PretestReply::Skip).unwrap();

    let task = test.until_task(|task| is_in(task, &LoopRunState::WaitsForGo));
    let time = task.learning.unwrap().time;
    assert_eq!((time.seconds, time.has_no_limit), (3060, true));
}

#[test]
fn with_the_retro_off_nothing_asks_at_the_end() {
    let test = start_with(&asks_the_idea(), |test| {
        let params = SettingsSetParams {
            key: vec!["retro".to_string()],
            value: json!("off"),
            shown: Value::Null,
        };
        test.arms.app.set_setting(&params).unwrap();
    });
    with_no_part(&test);
    until_the_idea(&test);

    explains(&test, ExplainReply::Skip).unwrap();

    assert_eq!(until_done(&test).retro, None);
}

#[test]
fn with_no_folder_your_line_has_no_repo() {
    let page = "https://example.com/keys";
    let opens = format!(
        "    - send: {{ sessionUpdate: tool_call, toolCallId: page-1, title: Fetch, kind: fetch, rawInput: {{ url: \"{page}\" }} }}\n"
    );
    let reader = turn(&opens, "The page says how long a key lives.");
    let writer = turn("", "Nothing to leave.");
    let coach = asks(&json!({ "url": page })) + &asks_the_idea();
    let actors = actors(&reader, &writer, &coach);
    let test = LoopTest::prepare_with_no_folder(FAKE_AGENT, &learning(), &actors);
    learn(&test, &[]);
    until_pretest(&test, is_asked);
    with_no_part(&test);
    until_the_idea(&test);
    explains(&test, ExplainReply::Skip).unwrap();

    saves(&test);

    until_done(&test);
    let pointer = pointers(&test)[0].clone();
    assert_eq!(pointer["repo"], Value::Null);
    assert_eq!(pointer["concepts"], json!(["idempotency"]));
    let note = pointer["note"].as_str().unwrap();
    let note = test.home.path().join("notes").join(format!("{note}.md"));
    let note = fs::read_to_string(note).unwrap();
    assert!(note.contains(UNCLEAR) && !note.contains("repo:"), "{note}");
}

#[test]
fn a_closed_question_takes_no_answer() {
    let test = until_explaining(&asks_the_idea());
    explains(&test, ExplainReply::Skip).unwrap();
    until_the_close(&test);

    let refused = explains(&test, ExplainReply::Skip);

    assert!(rpc_error(refused).message.contains("closed"));
}

#[test]
fn the_scribe_hears_what_you_got_wrong_and_makes_no_item_of_the_exercise() {
    let item = json!({
        "about": 1,
        "question": "Why does the client make the key?",
        "answer": "A retry sends the same one.",
        "is_shown_in_the_source": true,
        "format": "explain",
        "ability": "understanding",
        "source": { "kind": "code", "file": "example.ts", "lines": "1-1" },
    });
    let refused = json!({
        "name": "item_add",
        "arguments": item,
        "says": "No item: this code is the exercise, and it goes away. Use code that was there before, or a page that an arm read.",
    });
    let writes = "    - write: { path: example.ts, text: \"send(key)\\n\" }\n";
    let (reader, writer) = (finds_the_idea(), turn(writes, "Nothing to leave."));
    let coach = asks(&in_the_readme()) + &asks_the_idea();
    let scribe = turn(&format!("    - call_tool: {refused}\n"), "I kept it.");
    let [reader, writer, coach] = actors(&reader, &writer, &coach);
    let scribe = Actor {
        name: "scribe",
        fields: "tools: [read]",
        turns: &scribe,
    };
    let all = [reader, writer, coach, scribe];
    let test = LoopTest::prepare(FAKE_AGENT, &learning(), &all);
    learn(&test, &["README.md"]);
    let asked = until_pretest(&test, is_asked);
    let wrong = (right_choice(&asked) + 1) % 3;
    reply(&test, pick(0, wrong)).unwrap();
    with_no_part(&test);
    until_the_idea(&test);
    explains(&test, ExplainReply::Skip).unwrap();
    until_the_close(&test);
    closes(&test, RetroReply::Skip).unwrap();

    test.until_prompted("scribe");

    let told = &test.prompts("scribe")[0];
    for words in [
        "What happens to a second write?",
        IDEA,
        "Name only these files: README.md",
    ] {
        assert!(told.contains(words), "{told}");
    }
    let scribe = test.arm_of("scribe");
    let kept = || {
        let history = test.arms.app.arm_history(&scribe).unwrap();
        json!(history.updates).to_string().contains("I kept it.")
    };
    wait_until("the Scribe heard no", kept);
    assert_eq!(
        until_done(&test)
            .learning
            .unwrap()
            .ended
            .unwrap()
            .items_made,
        0
    );
}
