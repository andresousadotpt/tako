use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use jiff::{ToSpan, ZonedDateTime};
use serde_json::{Value, json};
use tako_integration::WAIT;
use tako_integration::git::{git, repo_with_readme};
use tako_integration::lessons::repo_of;
use tako_integration::loops::{Actor, LoopTest, call, turn};
use tako_protocol::arm::ArmId;
use tako_protocol::arm_file::{ArmOffPlace, ArmSetOffParams};
use tako_protocol::guess::{GuessAnswer, GuessReply, GuessedFile, TaskAnswerParams};
use tako_protocol::practice::{ItemRef, PracticeSourceParams};
use tako_protocol::retro::{RetroReply, TaskRetroParams};
use tako_protocol::task::{Confidence, LoopRun, LoopRunState, Task};
use takod::CoachTimes;
use tempfile::TempDir;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const LEARNS: &str = "learning: full\n";
const LIGHT: &str = "";
const CLIENT: &str = "client.ts";
const QUESTION: &str = "Why does the retry send a key?";
const RUNS_TESTS: &str = "    - send: { sessionUpdate: tool_call, toolCallId: run-1, title: npm test, kind: execute, rawInput: { command: npm test } }\n    - send: { sessionUpdate: tool_call_update, toolCallId: run-1, status: completed, rawOutput: { stdout: \"saves once: passed\" } }\n";
const OPENS_A_PAGE: &str = "    - send: { sessionUpdate: tool_call, toolCallId: page-1, title: Fetch, kind: fetch, rawInput: { url: \"https://example.com/spec\" } }\n";
const POLL: Duration = Duration::from_millis(20);
const LONG_ENOUGH_TO_FAIL: Duration = Duration::from_secs(2);

fn ship(learning: &str) -> String {
    format!(
        "name: ship\nintent: feature\n{learning}stages:\n    - stage: predict\n    - stage: write\n      arms: [writer]\n    - stage: compare\n    - stage: keep\n"
    )
}

fn writes() -> String {
    let write = format!("    - write: {{ path: {CLIENT}, text: \"send(key)\\nsave(key)\\n\" }}\n");
    turn(&(write + RUNS_TESTS + OPENS_A_PAGE), "A retry sends a key.")
}

fn runs(id: &str, status: &str, output: &str) -> String {
    let call = json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": "npm test", "kind": "execute", "rawInput": { "command": "npm test" } });
    let result = json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": status, "rawOutput": { "stdout": output } });
    format!("    - send: {call}\n    - send: {result}\n")
}

fn fixes(error: &str) -> String {
    let write = |text: &str| format!("    - write: {{ path: {CLIENT}, text: \"{text}\\n\" }}\n");
    let sed = json!({ "toolCallId": "fix-1", "title": "sed", "kind": "execute", "rawInput": { "command": "sed -i 's/send/await send/' client.ts" } });
    let steps = write("send(key)")
        + &runs("run-1", "failed", error)
        + &format!("    - ask_permission: {{ tool_call: {sed}, expect: allow_once }}\n")
        + &write("await send(key)")
        + &runs("run-2", "completed", "ok");
    turn(&steps, "It waits now.")
}

fn lets_the_fix_run(test: &LoopTest) {
    let started = Instant::now();
    loop {
        let session = Some(&test.arms.session);
        let open = test.arms.app.list_permissions(session).unwrap();
        if let Some(asked) = open.permissions.first() {
            let app = &test.arms.app;
            app.answer_permission(&asked.permission, "allow-once")
                .unwrap();
            return;
        }
        assert!(started.elapsed() < WAIT, "the fix never asked to run");
        thread::sleep(POLL);
    }
}

fn item(changes: Value) -> Value {
    let mut item = json!({
        "about": 1,
        "question": QUESTION,
        "answer": "A retry can send the same write twice.",
        "is_shown_in_the_source": true,
        "format": "explain",
        "ability": "understanding",
        "source": { "kind": "code", "file": CLIENT, "lines": "1-2" },
    });
    let changes = changes.as_object().unwrap().clone();
    item.as_object_mut().unwrap().extend(changes);
    item
}

fn adds(changes: Value) -> String {
    call("item_add", item(changes))
}

fn start(learning: &str, scribe: &str) -> LoopTest {
    start_with(&writes(), learning, scribe)
}

fn start_with(writer: &str, learning: &str, scribe: &str) -> LoopTest {
    start_in(repo_with_readme("# api\n"), writer, learning, scribe)
}

fn start_in(repo: TempDir, writer: &str, learning: &str, scribe: &str) -> LoopTest {
    let coach = turn("", "Nothing to ask.");
    let actor = |name, fields, turns| Actor {
        name,
        fields,
        turns,
    };
    let actors = [
        actor("writer", "tools: [read, edit, run]", writer),
        actor("coach", "tools: [read]\nshown_name: Coach", coach.as_str()),
        actor("scribe", "tools: [read]\nshown_name: Scribe", scribe),
    ];
    let test = LoopTest::prepare_in(
        repo,
        CoachTimes::default(),
        FAKE_AGENT,
        &ship(learning),
        &actors,
    );
    test.arms.start("writer", "/ship Give each request a key.");
    if writer.contains("ask_permission") {
        lets_the_fix_run(&test);
    }
    test.until_task(|task| is_done(task) && task.open_guess().is_some());
    test
}

fn is_done(task: &Task) -> bool {
    let run = task.run.as_ref();
    run.is_some_and(|run| run.state == LoopRunState::Done)
}

fn answer(test: &LoopTest, reply: GuessReply) -> Task {
    let params = TaskAnswerParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply,
        seconds: 9,
    };
    test.arms.app.answer_guess(&params).unwrap();
    test.until_task(|task| !task.compares.is_empty())
}

fn guesses(test: &LoopTest, path: &str, confidence: Confidence) -> Task {
    let mut repos = test.arms.app.list_repos().unwrap().repos;
    let file = GuessedFile {
        repo: repos.remove(0).repo,
        path: path.to_string(),
    };
    let answer_with = GuessAnswer::Files { files: vec![file] };
    let reply = GuessReply::Guess {
        answer: answer_with,
        confidence,
    };
    answer(test, reply)
}

fn is_surprised(test: &LoopTest) -> Task {
    guesses(test, "README.md", Confidence::Certain)
}

fn practice_folder(test: &LoopTest) -> PathBuf {
    let mut repos = test.arms.app.list_repos().unwrap().repos;
    let repo = repos.remove(0).repo;
    test.home.path().join("repos").join(repo.0).join("practice")
}

fn items(test: &LoopTest) -> Vec<String> {
    let entries = fs::read_dir(practice_folder(test)).into_iter().flatten();
    let texts = entries.map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap());
    texts.collect()
}

fn until(what: &str, is_so: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < WAIT, "never: {what}");
        thread::sleep(POLL);
    }
}

fn until_the_scribe_ends(test: &LoopTest, turns: usize) {
    until("the Scribe ends its turn", || {
        let activity = test.arms.app.list_activity(&test.arms.session).unwrap();
        let rows = serde_json::to_value(activity.rows).unwrap();
        let is_the_scribe = |row: &Value| row["arm"].as_str().unwrap().starts_with("scribe");
        let ended = |row: &&Value| is_the_scribe(row) && row["state"]["is"] == "ended";
        rows.as_array().unwrap().iter().filter(ended).count() >= turns
    });
}

fn ends_with(test: &LoopTest) -> String {
    let activity = test.arms.app.list_activity(&test.arms.session).unwrap();
    serde_json::to_string(&activity.rows).unwrap()
}

#[test]
fn a_surprise_becomes_an_item_with_its_source() {
    let tag = json!({ "name": "Idempotency", "about": "Doing it twice changes nothing", "files": [CLIENT] });
    let turns = turn(&(call("concept_tag", tag) + &adds(json!({}))), "Kept one.");
    let test = start(LIGHT, &turns);
    is_surprised(&test);
    until_the_scribe_ends(&test, 1);

    let told = &test.prompts("scribe")[0];
    assert!(told.contains("The user was certain."), "{told}");
    assert!(told.contains("client.ts (a surprise)"), "{told}");
    assert!(told.contains("1 item at most"), "{told}");
    let items = items(&test);
    assert_eq!(items.len(), 1, "{}", ends_with(&test));
    for part in [
        "from: surprise",
        "code: client.ts",
        "lines: 1-2",
        QUESTION,
        "## Answer",
    ] {
        assert!(items[0].contains(part), "{part} isn't in {}", items[0]);
    }
    let in_two_days = ZonedDateTime::now()
        .date()
        .saturating_add(2.days())
        .to_string();
    let due = test.task().compares[0].practice_due.clone();
    assert_eq!(due, Some(in_two_days));
}

fn commit(test: &LoopTest, text: &str) {
    fs::write(test.repo.path().join(CLIENT), text).unwrap();
    git(test.repo.path(), &["add", "-A"]);
    git(
        test.repo.path(),
        &["commit", "-q", "-m", "Change the client"],
    );
}

#[test]
fn an_item_follows_its_code_when_you_start_the_next_task() {
    let test = start(LIGHT, &turn(&adds(json!({})), "Kept one."));
    is_surprised(&test);
    until_the_scribe_ends(&test, 1);
    commit(&test, "log()\nsend(key)\nsave(key)\n");
    test.arms.start("writer", "/ship Log each request.");
    until("the item has a commit", || {
        items(&test)[0].contains("commit: ")
    });
    let item = items(&test).remove(0);
    assert!(item.contains("lines: 2-3"), "{item}");
    assert!(!item.contains("state:"), "{item}");

    test.until_task(|task| is_done(task) && task.task.0 == "task-2");
    commit(&test, "log()\nsendOnce()\n");
    test.arms.start("writer", "/ship Send it once.");
    until("the item says its code changed", || {
        items(&test)[0].contains("state: changed")
    });
}

const OLD_CODE: &str = "send()\nsave(key)\n";

fn a_bug_is_fixed(changes: Value) -> LoopTest {
    let repo = repo_with_readme("# api\n");
    fs::write(repo.path().join(CLIENT), OLD_CODE).unwrap();
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "Send each request"]);
    let test = start_in(repo, &writes(), LIGHT, &turn(&adds(changes), "One."));
    is_surprised(&test);
    until_the_scribe_ends(&test, 1);
    test
}

fn before_the_fix(file: &str, lines: &str) -> Value {
    json!({ "source": { "kind": "code", "file": file, "lines": lines, "before_the_fix": true } })
}

#[test]
fn an_item_about_a_fixed_bug_keeps_the_lines_that_had_it() {
    let test = a_bug_is_fixed(before_the_fix(CLIENT, "1-1"));
    let item = items(&test).pop().unwrap_or_else(|| ends_with(&test));
    let before = git(test.repo.path(), &["rev-parse", "HEAD"]);
    assert!(item.contains("before_the_fix: true"), "{item}");
    assert!(
        item.contains(&format!("commit: {}", before.trim())),
        "{item}"
    );

    commit(&test, "log()\nsend(key)\n");
    test.arms.start("writer", "/ship Log each request.");
    test.until_task(|task| is_done(task) && task.task.0 == "task-2");

    assert_eq!(items(&test), [item]);
    let file = fs::read_dir(practice_folder(&test)).unwrap().next();
    let name = file.unwrap().unwrap().path().with_extension("");
    let item = ItemRef {
        repo: Some(repo_of(&test)),
        name: name.file_name().unwrap().to_string_lossy().into_owned(),
    };
    let params = PracticeSourceParams { item };
    let shown = test.arms.app.practice_source(&params).unwrap();
    assert_eq!(shown.text.as_deref(), Some("send()"));
}

#[test]
fn lines_that_had_no_bug_to_fix_are_refused() {
    let mut runs_a_test = before_the_fix(CLIENT, "1-2");
    runs_a_test["format"] = json!("coding");
    runs_a_test["code"] = json!("send(____)");
    runs_a_test["command"] = json!("npm test");
    for (changes, why) in [
        (before_the_fix(CLIENT, "2-2"), "still in client.ts"),
        (before_the_fix(CLIENT, "1-9"), "had no lines 1-9"),
        (
            before_the_fix("README.md", "1-1"),
            "didn't change README.md",
        ),
        (runs_a_test, "the code as it is now"),
    ] {
        let test = a_bug_is_fixed(changes);
        assert!(items(&test).is_empty(), "{why}");
        assert!(ends_with(&test).contains(why), "{}", ends_with(&test));
    }
}

const GAP: &str = "send(____)\nsave(key)";

fn adds_a_gap() -> String {
    let changes = json!({ "format": "coding", "code": GAP, "command": "npm test" });
    turn(&adds(changes), "Kept one.")
}

fn proven_tests(test: &LoopTest) -> Vec<Value> {
    let file = practice_folder(test).with_file_name("proven-tests.jsonl");
    let text = fs::read_to_string(file).unwrap_or_default();
    let lines = text.lines().map(serde_json::from_str);
    lines.map(Result::unwrap).collect()
}

#[test]
fn a_test_that_passed_is_kept_outside_the_item_and_follows_the_code() {
    let test = start(LIGHT, &adds_a_gap());
    is_surprised(&test);
    until_the_scribe_ends(&test, 1);
    assert_eq!(items(&test).len(), 1, "{}", ends_with(&test));
    let kept = proven_tests(&test);
    assert_eq!(kept.len(), 1);
    assert_eq!(
        (&kept[0]["command"], &kept[0]["code"]),
        (&json!("npm test"), &json!(GAP))
    );
    assert_eq!(kept[0]["folder"], "");
    assert_eq!(kept[0]["source"]["commit"], Value::Null);

    commit(&test, "log()\nsend(key)\nsave(key)\n");
    let head = git(test.repo.path(), &["rev-parse", "HEAD"]);
    test.arms.start("writer", "/ship Log each request.");
    until("the record has the commit", || {
        let newest = proven_tests(&test).pop().unwrap();
        newest["source"]["commit"] == json!(head) && newest["source"]["lines"] == "2-3"
    });
}

#[test]
fn a_drill_keeps_its_test_as_one_of_a_drill() {
    let body = "send(key)\n  ____";
    let drill = json!({ "format": "drill", "code": body, "command": "npm test" });
    let test = start(LIGHT, &turn(&adds(drill), "Kept one."));
    is_surprised(&test);
    until_the_scribe_ends(&test, 1);
    let items = items(&test);
    assert_eq!(items.len(), 1, "{}", ends_with(&test));
    assert!(items[0].contains("format: drill"), "{}", items[0]);
    let kept = proven_tests(&test);
    assert_eq!(kept.len(), 1);
    assert_eq!(
        (&kept[0]["format"], &kept[0]["code"]),
        (&json!("drill"), &json!(body))
    );
}

#[test]
fn a_test_that_did_not_pass_on_its_own_is_never_kept() {
    let ran = |command: &str, status: &str| {
        let call = json!({ "sessionUpdate": "tool_call", "toolCallId": "run-1", "title": "Test", "kind": "execute", "rawInput": { "command": command } });
        let result = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "run-1", "status": status, "rawOutput": { "stdout": "1 test" } });
        let write =
            format!("    - write: {{ path: {CLIENT}, text: \"send(key)\\nsave(key)\\n\" }}\n");
        let steps = format!("{write}    - send: {call}\n    - send: {result}\n");
        turn(&steps, "A retry sends a key.")
    };
    for (command, status) in [
        ("npm test", "failed"),
        ("npm test", "in_progress"),
        ("cd web && npm test", "completed"),
    ] {
        let test = start_with(&ran(command, status), LIGHT, &adds_a_gap());
        is_surprised(&test);
        until_the_scribe_ends(&test, 1);
        assert_eq!(proven_tests(&test), [] as [Value; 0], "{command} {status}");
    }
}

#[test]
fn only_the_newest_run_of_all_arms_proves_a_test() {
    let write = format!("    - write: {{ path: {CLIENT}, text: \"send(key)\\nsave(key)\\n\" }}\n");
    let coach = turn("", "Nothing to ask.");
    let scribe = adds_a_gap();
    for (first, last, kept) in [("completed", "failed", 0), ("failed", "completed", 1)] {
        let writer = turn(
            &(write.clone() + &runs("run-1", first, "1 test")),
            "It sends a key.",
        );
        let checker = turn(&runs("run-1", last, "1 test"), "I ran the test.");
        let actor = |name, fields, turns| Actor {
            name,
            fields,
            turns,
        };
        let actors = [
            actor("writer", "tools: [read, edit, run]", writer.as_str()),
            actor("checker", "tools: [read, run]", checker.as_str()),
            actor("coach", "tools: [read]\nshown_name: Coach", coach.as_str()),
            actor(
                "scribe",
                "tools: [read]\nshown_name: Scribe",
                scribe.as_str(),
            ),
        ];
        let checks = "      arms: [writer]\n    - stage: check\n      arms: [checker]\n";
        let ship = ship(LIGHT).replace("      arms: [writer]\n", checks);
        let test = LoopTest::prepare_with(CoachTimes::default(), FAKE_AGENT, &ship, &actors);
        test.arms.start("writer", "/ship Give each request a key.");
        test.until_task(|task| is_done(task) && task.open_guess().is_some());
        is_surprised(&test);
        until_the_scribe_ends(&test, 1);
        assert_eq!(items(&test).len(), 1, "{}", ends_with(&test));
        assert_eq!(proven_tests(&test).len(), kept, "{first}, then {last}");
    }
}

#[test]
fn a_right_guess_you_were_sure_of_makes_no_item() {
    let test = start(LIGHT, &turn("", "Only tags."));
    guesses(&test, CLIENT, Confidence::Certain);
    until_the_scribe_ends(&test, 1);
    let told = &test.prompts("scribe")[0];
    assert!(told.contains("make no practice item"), "{told}");
    assert!(items(&test).is_empty());
}

#[test]
fn one_thing_makes_one_item() {
    let first = json!({ "source": { "kind": "code", "file": CLIENT, "lines": "1-1" } });
    let second = json!({ "question": "What does save do?", "source": { "kind": "code", "file": CLIENT, "lines": "2-2" } });
    let test = start(LEARNS, &turn(&(adds(first) + &adds(second)), "Two."));
    is_surprised(&test);
    until_the_scribe_ends(&test, 1);
    assert_eq!(items(&test).len(), 1);
    assert!(ends_with(&test).contains("Each line can become one item"));
}

#[test]
fn a_source_that_isnt_real_makes_no_item() {
    let source = |source: Value| json!({ "source": source });
    let refused = [
        (
            source(json!({ "kind": "code", "file": CLIENT, "lines": "1-9" })),
            "has no lines 1-9",
        ),
        (
            source(json!({ "kind": "code", "file": "../client.ts", "lines": "1-2" })),
            "Not in the repo",
        ),
        (
            source(json!({ "kind": "doc", "url": "https://example.com/other", "tier": 1 })),
            "No arm opened",
        ),
        (
            source(json!({ "kind": "doc", "url": "http://example.com/spec", "tier": 1 })),
            "isn't an https link",
        ),
        (
            source(
                json!({ "kind": "test", "file": CLIENT, "lines": "1-2", "command": "npm run lint" }),
            ),
            "No arm ran npm run lint",
        ),
        (
            json!({ "format": "trace", "choices": ["twice", "never"], "right": 1, "code": "send(key)", "command": "npm test" }),
            "doesn't have the right choice",
        ),
    ];
    for (changes, why) in refused {
        let test = start(LIGHT, &turn(&adds(changes), "One."));
        is_surprised(&test);
        until_the_scribe_ends(&test, 1);
        assert!(items(&test).is_empty(), "{why}");
        assert!(
            ends_with(&test).contains(why),
            "{why}: {}",
            ends_with(&test)
        );
    }
}

#[test]
fn an_answer_that_ran_or_was_read_becomes_an_item() {
    let page = json!({ "kind": "doc", "url": "https://example.com/spec", "tier": 1 });
    let proven = [
        json!({ "source": page }),
        json!({ "source": { "kind": "test", "file": CLIENT, "lines": "1-2", "command": "npm test" } }),
        json!({ "format": "trace", "choices": ["saves once", "saves twice"], "right": 1, "code": "send(key)", "command": "npm test" }),
    ];
    for changes in proven {
        let test = start(LIGHT, &turn(&adds(changes), "One."));
        is_surprised(&test);
        until_the_scribe_ends(&test, 1);
        assert_eq!(items(&test).len(), 1, "{}", ends_with(&test));
    }
}

#[test]
fn an_answer_the_scribe_only_reasoned_makes_no_item() {
    let reasoned = json!({ "is_shown_in_the_source": false });
    let test = start(LIGHT, &turn(&adds(reasoned), "None."));
    is_surprised(&test);
    until_the_scribe_ends(&test, 1);
    assert!(items(&test).is_empty());
    let has_room = test.run_file();
    assert!(has_room.contains("items_made: 0"), "{has_room}");
}

#[test]
fn your_note_reaches_the_scribe_too() {
    let second = json!({ "about": 2, "question": "What does save do?", "source": { "kind": "code", "file": CLIENT, "lines": "2-2" } });
    let turns = turn("", "None.") + &turn(&adds(second), "One.");
    let test = start(LEARNS, &turns);
    let task = is_surprised(&test);
    until_the_scribe_ends(&test, 1);
    let session = &test.arms.session;
    let app = &test.arms.app;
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
    until_the_scribe_ends(&test, 2);
    let told = &test.prompts("scribe")[1];
    assert!(
        told.contains("2. The user wrote what surprised them: That save runs twice."),
        "{told}"
    );
    let items = items(&test);
    assert!(items[0].contains("from: your_note"), "{items:?}");
}

#[test]
fn an_error_that_an_arm_fixed_with_a_command_becomes_an_item_that_hides_the_fix() {
    let cause = json!({
        "question": "The Writer hit this error. What caused it?",
        "answer": "send() was never awaited, so the test got a Promise.",
        "ability": "debugging",
        "source": { "kind": "error" },
    });
    let writer = fixes("expected 200, got Promise");
    let test = start_with(&writer, LIGHT, &turn(&adds(cause), "One."));
    guesses(&test, CLIENT, Confidence::Certain);
    until_the_scribe_ends(&test, 1);
    let told = &test.prompts("scribe")[0];
    assert!(told.contains("-send(key)"), "{told}");
    assert!(told.contains("+await send(key)"), "{told}");
    let items = items(&test);
    assert_eq!(items.len(), 1, "{}", ends_with(&test));
    assert!(items[0].contains("from: fixed_error"), "{}", items[0]);
    assert!(items[0].contains("passed_with: npm test"), "{}", items[0]);
}

#[test]
fn a_missing_import_or_a_surprise_leaves_no_room_for_the_error() {
    let missing = fixes("Error: Cannot find module './keys'");
    let test = start_with(&missing, LIGHT, &turn("", "None."));
    guesses(&test, CLIENT, Confidence::Certain);
    until_the_scribe_ends(&test, 1);
    assert!(!test.prompts("scribe")[0].contains("An arm hit this error"));

    let teaches = fixes("expected 200, got Promise");
    let test = start_with(&teaches, LIGHT, &turn("", "None."));
    is_surprised(&test);
    until_the_scribe_ends(&test, 1);
    assert!(!test.prompts("scribe")[0].contains("An arm hit this error"));
}

const ENDS_IN_AN_ERROR: &str = "    - expect: session/prompt\n    - error:\n          code: -32000\n          message: The model is overloaded.\n";
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";
const HEADINGS: &str = "# Your handoff";

fn run_of(task: &Task) -> &LoopRun {
    task.run.as_ref().unwrap()
}

fn until_there_is_no_item(test: &LoopTest) {
    let task = test.until_task(|task| run_of(task).no_practice_item);
    assert_eq!(run_of(&task).state, LoopRunState::Done);
    assert!(items(test).is_empty());
}

fn the_scribes_arm(test: &LoopTest) -> ArmId {
    until("the Scribe gets its prompt", || {
        !test.prompts("scribe").is_empty()
    });
    let info = test.arms.app.get_session(&test.arms.session).unwrap();
    let mut arms = info.arms.into_iter().map(|arm| arm.arm);
    arms.find(|arm| arm.0.starts_with("scribe")).unwrap()
}

#[test]
fn a_scribe_that_ends_in_an_error_says_it_made_no_item() {
    let test = start(LIGHT, ENDS_IN_AN_ERROR);
    is_surprised(&test);
    until_there_is_no_item(&test);
}

#[test]
fn a_scribe_that_cant_start_says_it_made_no_item() {
    let test = start(LIGHT, "");
    let arm = "name: scribe\ntools: [read]\nmodel: { agent: missing }\nprompt: Keep.\n";
    fs::write(test.home.path().join("arms/scribe.yaml"), arm).unwrap();
    is_surprised(&test);
    until_there_is_no_item(&test);
}

#[test]
fn a_scribe_you_stop_says_it_made_no_item() {
    let test = start(LIGHT, HANGS);
    is_surprised(&test);
    let scribe = the_scribes_arm(&test);
    test.arms.app.stop_arm(&scribe).unwrap();
    until_there_is_no_item(&test);
}

#[test]
fn a_restart_that_stops_the_scribe_says_it_made_no_item() {
    let test = start(LIGHT, HANGS);
    is_surprised(&test);
    the_scribes_arm(&test);
    let test = test.restart_takod("scribe", "");
    until_there_is_no_item(&test);
}

#[test]
fn a_scribe_that_ran_fine_and_kept_nothing_says_nothing() {
    let test = start(LIGHT, &turn("", "Nothing to keep."));
    is_surprised(&test);
    until_the_scribe_ends(&test, 1);
    let scribe = the_scribes_arm(&test);
    test.arms.app.stop_arm(&scribe).unwrap();
    assert!(!run_of(&test.task()).no_practice_item);
    assert!(!test.run_file().contains("scribe_failed"));
}

#[test]
fn a_scribe_you_turned_off_says_nothing() {
    let test = start_with(&writes(), LIGHT, "");
    let params = ArmSetOffParams {
        name: "scribe".to_string(),
        place: ArmOffPlace::You,
        is_off: true,
    };
    test.arms.app.set_arm_off(&params).unwrap();
    is_surprised(&test);
    until("tako tries to keep", || {
        test.run_file().contains("has_kept: true")
    });
    thread::sleep(LONG_ENOUGH_TO_FAIL);
    assert!(!run_of(&test.task()).no_practice_item);
}

#[test]
fn the_coach_and_the_scribe_go_by_name_and_owe_no_handoff() {
    let test = start(LIGHT, &turn("", "None."));
    is_surprised(&test);
    until_the_scribe_ends(&test, 1);

    let rows = test
        .arms
        .app
        .list_activity(&test.arms.session)
        .unwrap()
        .rows;
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    for name in ["Coach", "Scribe"] {
        assert!(names.contains(&name), "{names:?}");
    }
    assert!(test.prompts("writer")[0].contains(HEADINGS));
    for side_arm in ["coach", "scribe"] {
        let told = &test.prompts(side_arm)[0];
        assert!(!told.contains(HEADINGS), "{told}");
    }
}

#[test]
fn a_loop_that_doesnt_teach_starts_no_scribe() {
    let writer = writes();
    let actors = [
        Actor {
            name: "writer",
            fields: "tools: [read, edit]",
            turns: &writer,
        },
        Actor {
            name: "scribe",
            fields: "tools: [read]",
            turns: "",
        },
    ];
    let test = LoopTest::prepare(FAKE_AGENT, &ship("learning: none\n"), &actors);
    test.arms.start("writer", "/ship Give each request a key.");
    test.until_task(is_done);
    test.arms.app.list_activity(&test.arms.session).unwrap();
    assert!(!test.run_file().contains("has_kept: true"));
    assert!(test.prompts("scribe").is_empty());
}
