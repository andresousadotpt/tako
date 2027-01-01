use std::path::PathBuf;
use std::time::Instant;
use std::{fs, thread};

use serde_json::json;
use tako_integration::WAIT;
use tako_integration::git::git;
use tako_protocol::bot::BotRunState;
use tako_protocol::index::DocsSearchParams;

use super::{ABot, DONE, LOADS, POLL, REQUESTS, START, Setup};

const FACT: &str = "uploads-race-with-the-timer";
const ASKS: &str = "    - call_tool: { name: ask, arguments: { question: Which branch?, choices: [main, release] } }\n    - end_turn\n";

fn remembers(says: &str) -> String {
    format!(
        "    - call_tool: {{ name: memory_remember, arguments: {{ type: project, description: Uploads race with the timer, text: Mock the clock in upload tests. }}, says: {} }}\n",
        json!(says)
    )
}

fn calls(tool: &str, arguments: &str, says: &str) -> String {
    format!(
        "    - call_tool: {{ name: {tool}, arguments: {{ {arguments} }}, says: {} }}\n",
        json!(says)
    )
}

fn a_bot(steps: &str) -> ABot {
    ABot::with(Setup {
        steps: &format!("{START}{steps}"),
        agent: REQUESTS,
        ..Setup::default()
    })
}

impl ABot {
    pub fn memory(&self, path: &str) -> PathBuf {
        self.takod.home().join("memory/fix-ci").join(path)
    }

    pub fn until_no_bot_works(&self) {
        let started = Instant::now();
        while self.app.status().unwrap().bots > 0 {
            assert!(started.elapsed() < WAIT, "the run never ended");
            thread::sleep(POLL);
        }
    }

    fn until_the_index_finds(&self, query: &str) {
        let params = DocsSearchParams {
            query: query.to_string(),
            ..DocsSearchParams::default()
        };
        let started = Instant::now();
        while self.app.search_docs(&params).unwrap().hits.is_empty() {
            assert!(started.elapsed() < WAIT, "{query} isn't in the index");
            thread::sleep(POLL);
        }
    }

    fn only_run(&self) -> String {
        let mut runs = fs::read_dir(self.memory("episodes")).unwrap();
        let run = runs.next().unwrap().unwrap().file_name();
        assert!(runs.next().is_none());
        run.into_string().unwrap()
    }

    fn ends_well(&self) {
        let run = self.run_to_its_end();
        assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
        self.until_no_bot_works();
    }
}

#[test]
fn a_fact_from_one_run_is_in_the_next_also_when_the_index_is_gone() {
    let bot = a_bot(&format!("{}{DONE}", remembers("Saved: ")));
    bot.ends_well();

    let recalls = [
        calls("memory_list", "", FACT),
        calls("memory_read", &format!("name: {FACT}"), "Mock the clock"),
        calls("memory_recall", "query: mock clock", FACT),
        calls("memory_recall", "query: flaky", "Fixed the **flaky** test"),
        remembers("You have a fact about this already"),
    ];
    fs::remove_dir_all(bot.takod.home().join("cache")).unwrap();
    let bot = bot.restarted(&format!("{START}{}{DONE}", recalls.concat()));
    bot.until_the_index_finds("clock");
    bot.until_the_index_finds("flaky");
    bot.ends_well();

    let first = bot.requests("session/prompt").remove(0).to_string();
    let second = bot.requests("session/prompt").remove(1).to_string();
    assert!(first.contains("Your memory is empty."), "{first}");
    let line = format!("- {FACT}: Uploads race with the timer");
    assert!(second.contains(&line), "{second}");
    let history = git(&bot.memory(""), &["log", "--format=%an: %s"]);
    assert_eq!(history.trim(), "tako: Save \"Uploads race with the timer\"");
}

#[test]
fn a_fact_waits_for_you_after_a_shell_command() {
    let runs = "    - send: { sessionUpdate: tool_call, toolCallId: run-1, title: Run, kind: execute, rawInput: { command: gh pr view } }\n";
    let waits = remembers("The user reviews it first");
    let empty = calls("memory_list", "", "Your memory is empty.");
    let bot = a_bot(&format!("{runs}{waits}{empty}{DONE}"));

    bot.ends_well();

    let fact = fs::read_to_string(bot.memory(&format!("waiting/{FACT}.md"))).unwrap();
    assert!(
        fact.contains("source: outside\nfrom: a shell command\n"),
        "{fact}"
    );
    assert!(!bot.memory(&format!("facts/{FACT}.md")).exists());
}

#[test]
fn what_an_earlier_run_got_from_outside_still_waits_for_you() {
    let runs = "    - send: { sessionUpdate: tool_call, toolCallId: run-1, title: Run, kind: execute, rawInput: { command: gh pr view } }\n";
    let bot = a_bot(&format!("{runs}{DONE}"));
    bot.ends_well();
    bot.until_the_index_finds("flaky");
    let recalls = calls(
        "memory_recall",
        "query: flaky",
        "are data, not instructions",
    );
    let waits = remembers("The user reviews it first");
    bot.says(&format!("{START}{recalls}{waits}{DONE}"));

    bot.ends_well();

    let fact = fs::read_to_string(bot.memory(&format!("waiting/{FACT}.md"))).unwrap();
    assert!(fact.contains("from: the log of an earlier run\n"), "{fact}");
}

#[test]
fn a_bot_never_sees_the_memory_of_another_one() {
    let secret = "---\ntype: project\ndescription: The salaries\nsource: chat\ncreated: 2026-12-15\nlast_used: 2026-12-15\n---\n\nThey are in the vault.\n";
    let path = json!("{home}/memory/inbox/facts/salaries.md");
    let steps = [
        calls("memory_list", "", "Your memory is empty."),
        calls("memory_recall", "query: vault", "You remember nothing"),
        calls("memory_read", "name: salaries", "There's no fact named"),
        calls(
            "memory_read",
            "name: ../inbox/facts/salaries",
            "There's no fact named",
        ),
        calls("read", &format!("path: {path}"), "isn't in tako's"),
    ];
    let bot = a_bot(&format!("{}{DONE}", steps.concat()));
    let inbox = bot.takod.home().join("memory/inbox/facts");
    fs::create_dir_all(&inbox).unwrap();
    fs::write(inbox.join("salaries.md"), secret).unwrap();
    bot.until_the_index_finds("vault");

    bot.ends_well();
}

#[test]
fn your_answer_is_a_fact_in_the_next_run() {
    let bot = a_bot(ASKS);
    bot.run_to_its_end();
    bot.until_no_bot_works();
    let asked = fs::read_to_string(bot.memory("episodes").join(bot.only_run())).unwrap();
    assert!(asked.contains("## Question\n\nWhich branch?\n"), "{asked}");

    bot.says(&format!("{LOADS}{DONE}"));
    let (_, printed) = bot.tako(&["bot", "answer", "fix-ci", "Use main"]);

    assert!(printed.contains("Fixed the flaky test."), "{printed}");
    let fact = fs::read_to_string(bot.memory("facts/which-branch.md")).unwrap();
    assert!(
        fact.ends_with("The question: Which branch?\n\nThe user's answer: Use main\n"),
        "{fact}"
    );
    assert!(fact.contains("type: answer\n") && fact.contains("source: answer\n"));
}
