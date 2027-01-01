use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::lesson_answers::answer_the_lesson;
use tako_integration::lessons::{
    actors, asks, explains, finds_the_idea, in_the_readme, is_asked, is_in, learn, learning, pick,
    reply, right_choice, skips_to_the_end, until_pretest, until_the_close, until_the_idea,
    uses_time,
};
use tako_integration::loops::{LoopTest, call, turn};
use tako_protocol::blank::{Blank, BlankReply, BlankState, TaskBlankParams};
use tako_protocol::client::CallError;
use tako_protocol::explain::ExplainReply;
use tako_protocol::learning_session::{Form, PretestReply, TaskDueParams, TimeReply};
use tako_protocol::retro::Retro;
use tako_protocol::task::{LoopRunState, Task};
use tako_protocol::types::Empty;
use takod::{CoachTimes, Config};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const FILE: &str = "retry.ts";
const YOURS: &str = "function giveUp(error, tries) {\n  return tries > 2\n}";
const WRITERS: &str = "function giveUp(error, tries) {\n  return error.final || tries > 4\n}";
const ONLY_THE_WRITERS: &str = "error.final";
const WHY_NOT: &str = "A wrong password is sent again.";
const PAGE: &str = "https://example.com/keys";
const OPENS_THE_PAGE: &str = "    - send: { sessionUpdate: tool_call, toolCallId: page-1, title: Fetch, kind: fetch, rawInput: { url: \"https://example.com/keys\" } }\n";
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";

fn blank(own: Option<&str>) -> Value {
    let mut blank = json!({
        "file": FILE,
        "line": 2,
        "name": "giveUp(error, tries)",
        "decide": "When does the client stop trying?",
    });
    if let Some(own) = own {
        blank["own"] = json!(own);
    }
    blank
}

fn writes_the_stub() -> String {
    let text = "send(batch)\\nfunction giveUp(error, tries) {\\n  return false\\n}\\n";
    format!("    - write: {{ path: {FILE}, text: \"{text}\" }}\n")
}

fn leaves(own: Option<&str>) -> String {
    let step = writes_the_stub() + &call("blank_leave", blank(own));
    turn(&step, "I left giveUp().")
}

fn checks(is_right: bool, why: &str) -> String {
    let checked = json!({ "right": is_right, "why": why });
    turn(&call("answer_check", checked), "I checked it.")
}

fn is_a_real_decision() -> String {
    checks(true, "Two people would stop at different times.")
}

fn start(writer: &str, coach: &str) -> LoopTest {
    let coach = asks(&in_the_readme()) + coach;
    let reader = finds_the_idea();
    let test = LoopTest::prepare(FAKE_AGENT, &learning(), &actors(&reader, writer, &coach));
    learn(&test, &["README.md"]);
    until_pretest(&test, is_asked);
    test
}

fn go(test: &LoopTest) {
    test.until_task(|task| is_in(task, &LoopRunState::WaitsForGo));
    test.press_go();
}

fn new_to_you(writer: &str, coach: &str) -> LoopTest {
    let test = start(writer, coach);
    reply(&test, PretestReply::Skip).unwrap();
    go(&test);
    test
}

fn you_know_a_part(writer: &str, coach: &str) -> LoopTest {
    let test = start(writer, coach);
    for question in 0..2 {
        reply(&test, pick(question, right_choice(&test.task()))).unwrap();
    }
    reply(&test, PretestReply::GoOn).unwrap();
    go(&test);
    test
}

fn answer(test: &LoopTest, reply: BlankReply) -> Result<Empty, CallError> {
    test.arms.app.answer_blank(&TaskBlankParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply,
    })
}

fn until_blank(test: &LoopTest, is_so: impl Fn(&BlankState) -> bool) -> Blank {
    let is_so = |task: &Task| task.blank.as_ref().is_some_and(|own| is_so(&own.state));
    test.until_task(is_so).blank.unwrap()
}

fn until_open(test: &LoopTest) -> Blank {
    let blank = until_blank(test, |state| *state == BlankState::Open);
    test.until_task(waits_for_you);
    blank
}

fn until_checked(test: &LoopTest, is_right: bool) -> Blank {
    until_blank(
        test,
        |state| matches!(state, BlankState::Done { check: Some(own) } if own.is_right == is_right),
    )
}

fn waits_for_you(task: &Task) -> bool {
    is_in(task, &LoopRunState::WaitsForYourPart)
}

fn your_file(test: &LoopTest) -> PathBuf {
    let arms = test.arms.app.get_session(&test.arms.session).unwrap().arms;
    let worktree = arms.into_iter().find_map(|arm| arm.worktree).unwrap();
    worktree.join(FILE)
}

fn you_write(test: &LoopTest, text: &str) {
    fs::write(your_file(test), format!("send(batch)\n{text}\n")).unwrap();
}

fn of_your_part(events: &str) -> Vec<Value> {
    let events = events
        .lines()
        .map(|line| serde_json::from_str(line).unwrap());
    events
        .filter(|event: &Value| event["question"] == "blank")
        .collect()
}

#[test]
fn what_is_new_to_you_starts_with_an_example_and_you_can_change_your_part() {
    let coach = is_a_real_decision() + &checks(false, WHY_NOT) + &checks(true, "It stops.");
    let test = new_to_you(&leaves(None), &coach);
    until_open(&test);

    let learning = test.task().learning.unwrap();
    assert_eq!(learning.form, Some(Form::ExampleFirst));
    assert!(learning.hidden_arms.is_empty());
    let prompt = &test.prompts("writer")[0];
    for words in ["one worked example", "one function or one test", "a copy"] {
        assert!(prompt.contains(words), "{prompt}");
    }
    assert!(!prompt.contains("side_effects"), "{prompt}");

    assert!(
        rpc_error(answer(&test, BlankReply::Done))
            .message
            .contains("didn't change")
    );
    assert!(answer(&test, BlankReply::GoOn).is_err());
    you_write(&test, YOURS);
    answer(&test, BlankReply::Done).unwrap();
    let wrong = until_checked(&test, false);
    assert_eq!(wrong.versions, None);
    assert!(waits_for_you(&test.task()));
    assert!(of_your_part(&test.learner_events()).is_empty());

    answer(&test, BlankReply::ChangeIt).unwrap();
    until_open(&test);
    you_write(&test, WRITERS);
    answer(&test, BlankReply::Done).unwrap();
    until_checked(&test, true);
    answer(&test, BlankReply::GoOn).unwrap();

    skips_to_the_end(&test);
    let events = of_your_part(&test.learner_events());
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["outcome"], "close");
    assert_eq!(events[0]["files"], json!(["README.md"]));
    assert!(answer(&test, BlankReply::GoOn).is_err());
}

#[test]
fn you_try_first_and_then_see_both_versions() {
    let mut without = json!({ "name": "blank_leave", "arguments": blank(None) });
    without["says"] = json!(
        "Give your own version of the part in `own`. The user sees it after they wrote theirs."
    );
    let step = writes_the_stub()
        + &format!("    - call_tool: {without}\n")
        + &call("blank_leave", blank(Some(WRITERS)));
    let writer = turn(&step, "I left giveUp().");
    let coach = is_a_real_decision() + &checks(false, WHY_NOT);
    let test = you_know_a_part(&writer, &coach);
    until_open(&test);

    let task = test.task();
    let writer = test.arm_of("writer");
    assert_eq!(task.learning.as_ref().unwrap().form, Some(Form::TryFirst));
    assert!(task.hides(&writer));
    assert!(!json!(task).to_string().contains(ONLY_THE_WRITERS));
    let history = test.arms.app.arm_history(&writer).unwrap();
    assert!(
        !json!(history.updates)
            .to_string()
            .contains(ONLY_THE_WRITERS)
    );

    you_write(&test, YOURS);
    answer(&test, BlankReply::Done).unwrap();
    let versions = until_checked(&test, false).versions.unwrap();
    assert_eq!(versions.yours.as_deref(), Some(YOURS));
    assert_eq!(versions.writers, WRITERS);
    assert!(!test.task().hides(&writer));
    let asked = test.prompts("coach").pop().unwrap();
    assert!(asked.contains(ONLY_THE_WRITERS), "{asked}");

    answer(&test, BlankReply::GoOn).unwrap();
    skips_to_the_end(&test);
    let events = of_your_part(&test.learner_events());
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["outcome"], "wrong");
}

#[test]
fn a_part_you_hand_back_shows_the_writers_version_and_makes_no_debt() {
    let test = you_know_a_part(&leaves(Some(WRITERS)), &is_a_real_decision());
    until_open(&test);

    answer(&test, BlankReply::HandBack).unwrap();

    let versions = until_blank(&test, |state| *state == BlankState::HandedBack).versions;
    let versions = versions.unwrap();
    assert_eq!((versions.yours, versions.writers.as_str()), (None, WRITERS));
    assert!(waits_for_you(&test.task()));
    assert_eq!(test.prompts("writer").len(), 1);
    answer(&test, BlankReply::GoOn).unwrap();
    skips_to_the_end(&test);
    let events = of_your_part(&test.learner_events());
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["how"], "handed_back");
    assert_eq!(events[0]["debt"], Value::Null);
}

#[test]
fn with_no_version_to_show_the_writer_writes_what_you_hand_back() {
    let writer = leaves(None) + &turn("", "I wrote giveUp().");
    let test = new_to_you(&writer, &is_a_real_decision());
    until_open(&test);

    answer(&test, BlankReply::HandBack).unwrap();

    skips_to_the_end(&test);
    assert!(test.prompts("writer")[1].contains("handed `giveUp(error, tries)`"));
    assert!(!test.learner_events().contains("\"debt\""));
}

#[test]
fn a_part_with_no_decision_is_left_again_once() {
    let writer = leaves(None) + &leaves(None);
    let no_decision = checks(false, "Anyone would type the same code.");
    let coach = no_decision.clone() + &no_decision;
    let test = new_to_you(&writer, &coach);

    until_open(&test);

    let prompts = test.prompts("writer");
    assert_eq!(prompts.len(), 2);
    assert!(prompts[1].contains("leave another part"), "{}", prompts[1]);
}

#[test]
fn with_no_part_for_you_the_loop_says_so_and_waits() {
    let test = new_to_you(&turn("", "Nothing to leave."), "");

    let task = test.until_task(waits_for_you);

    assert!(task.learning.unwrap().has_no_part_for_you);
    answer(&test, BlankReply::GoOn).unwrap();
    skips_to_the_end(&test);
    assert!(of_your_part(&test.learner_events()).is_empty());
}

#[test]
fn the_coach_asks_about_the_idea_as_it_checks_your_part() {
    let idea = "Why does the client stop?";
    let checked = json!({ "right": true, "why": "It stops." });
    let asked = json!({ "text": idea, "ability": "understanding" });
    let both = call("answer_check", checked) + &call("question_ask", asked);
    let coach = is_a_real_decision() + &turn(&both, "I checked it and asked.");
    let test = new_to_you(&leaves(None), &coach);
    until_open(&test);
    you_write(&test, WRITERS);
    answer(&test, BlankReply::Done).unwrap();
    until_checked(&test, true);
    assert_eq!(test.task().explain, None);
    uses_time(&test, TimeReply::Used { seconds: 3000 });

    answer(&test, BlankReply::GoOn).unwrap();

    assert_eq!(until_the_idea(&test).question, idea);
    assert_eq!(test.prompts("coach").len(), 3);
    explains(&test, ExplainReply::Skip).unwrap();
    until_the_close(&test);
}

#[test]
fn a_part_that_nobody_checked_counts_for_nothing_until_you_try_again() {
    let coach = is_a_real_decision()
        + &turn("", "I can't tell.")
        + &checks(true, "It stops after the third try.");
    let test = new_to_you(&leaves(None), &coach);
    until_open(&test);
    you_write(&test, YOURS);

    answer(&test, BlankReply::Done).unwrap();
    until_blank(&test, |state| *state == BlankState::NotChecked);
    assert!(of_your_part(&test.learner_events()).is_empty());

    answer(&test, BlankReply::CheckAgain).unwrap();
    until_checked(&test, true);
    let events = of_your_part(&test.learner_events());
    assert_eq!(events[0]["outcome"], "right");
}

#[test]
fn a_restart_while_the_coach_checks_leaves_your_part_not_checked() {
    let coach = is_a_real_decision() + HANGS;
    let test = new_to_you(&leaves(None), &coach);
    until_open(&test);
    you_write(&test, YOURS);
    answer(&test, BlankReply::Done).unwrap();
    until_blank(&test, |state| *state == BlankState::Done { check: None });

    let test = test.restart_takod("coach", "");

    until_blank(&test, |state| *state == BlankState::NotChecked);
    assert!(waits_for_you(&test.task()));
    answer(&test, BlankReply::GoOn).unwrap();
    skips_to_the_end(&test);
    assert!(of_your_part(&test.learner_events()).is_empty());
}

#[test]
fn with_no_folder_your_part_counts_for_the_concept() {
    let writer = leaves(None);
    let coach = asks(&json!({ "url": PAGE })) + &is_a_real_decision() + &checks(true, "It stops.");
    let reader = turn(OPENS_THE_PAGE, "The page says how long a key lives.");
    let actors = actors(&reader, &writer, &coach);
    let test = LoopTest::prepare_with_no_folder(FAKE_AGENT, &learning(), &actors);
    learn(&test, &[]);
    until_pretest(&test, is_asked);
    reply(&test, PretestReply::Skip).unwrap();
    go(&test);
    let open = until_open(&test);

    let prompt = &test.prompts("writer")[0];
    assert!(prompt.contains("Make new files only."), "{prompt}");
    let scratch = test.home.path().join("scratch");
    let yours = file_in(&scratch, &open.path).unwrap();
    fs::write(yours, format!("send(batch)\n{YOURS}\n")).unwrap();
    answer(&test, BlankReply::Done).unwrap();
    until_checked(&test, true);

    let home = test.home.path().join("learner/events.jsonl");
    let events = of_your_part(&fs::read_to_string(home).unwrap());
    assert_eq!(events[0]["outcome"], "right");
    assert_eq!(events[0]["concepts"], json!(["idempotency"]));
    assert_eq!(events[0]["files"], Value::Null);
}

fn file_in(folder: &Path, name: &str) -> Option<PathBuf> {
    let mut entries = fs::read_dir(folder).ok()?.filter_map(Result::ok);
    entries.find_map(|entry| {
        let path = entry.path();
        if path.is_dir() {
            return file_in(&path, name);
        }
        (entry.file_name() == name).then_some(path)
    })
}

#[test]
fn an_exercise_is_never_a_pull_request() {
    let test = new_to_you(&leaves(None), &is_a_real_decision());
    until_open(&test);

    let draft = test.arms.app.pull_requests(&test.arms.session).unwrap();

    assert!(your_file(&test).exists());
    assert_eq!(draft.draft.repos, []);
}

#[test]
fn a_go_on_while_the_empty_due_items_go_on_leaves_the_close_to_you() {
    let question = json!({ "text": "Why does it stop?", "ability": "understanding" });
    let coach = is_a_real_decision() + &turn(&call("question_ask", question), "I asked.");
    let writer = leaves(None) + &turn("", "I wrote it.");
    let test = new_to_you(&writer, &coach);
    until_open(&test);
    answer(&test, BlankReply::HandBack).unwrap();
    until_the_idea(&test);
    explains(&test, ExplainReply::Skip).unwrap();

    let go_on = |task: &Task| {
        test.arms.app.end_due_items(&TaskDueParams {
            session: task.session.clone(),
            task: task.task.clone(),
        })
    };
    test.until_task(|task| go_on(task).is_ok() || task.retro.is_some());

    until_the_close(&test);
    thread::sleep(Duration::from_millis(500));
    assert!(is_in(&test.task(), &LoopRunState::WaitsForYourPart));
}

#[test]
fn the_loop_that_tako_ships_runs_to_its_end() {
    let question = json!({ "text": "Why does it stop?", "ability": "understanding" });
    let coach: String = [
        asks(&in_the_readme()),
        is_a_real_decision(),
        turn(&call("question_ask", question), "I asked."),
        checks(true, "More tries can't help."),
    ]
    .concat();
    let (reader, writer) = (finds_the_idea(), leaves(None) + &turn("", "I wrote it."));
    let actors = actors(&reader, &writer, &coach);
    let test = LoopTest::prepare_changed(
        repo_with_readme("# api\n"),
        CoachTimes::default(),
        |config| config.auto_picks_from = Config::new(config.home.clone()).auto_picks_from,
        FAKE_AGENT,
        "name: ship\nintent: feature\nstages:\n    - stage: write\n      arms: [writer]\n",
        &actors,
    );
    test.arms
        .start("reader", "Teach me why README.md says api.");

    let (steps, went) = (Cell::new(0), Cell::new(false));
    let done = test.until_task(|task| {
        if is_in(task, &LoopRunState::WaitsForGo) && !went.replace(true) {
            test.press_go();
        }
        if is_in(task, &LoopRunState::WaitsForYourPart) {
            let answered = answer_the_lesson(&test.arms.app, task, "It would never stop.");
            steps.set(steps.get() + usize::from(answered.is_some()));
        }
        is_in(task, &LoopRunState::Done)
    });

    assert_eq!(done.plan.unwrap().loop_choice.runs, "learning");
    assert!(done.learning.unwrap().ended.is_some());
    assert_eq!(done.retro, Some(Retro::Over));
    assert!(steps.get() >= 6, "{steps:?}");
    let events = test.learner_events();
    assert!(events.contains("explain_back"), "{events}");
    assert!(!events.contains("\"debt\""), "{events}");
}
