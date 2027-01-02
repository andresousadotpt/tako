use std::fs;

use tako_integration::arms::rpc_error;
use tako_integration::git::git;
use tako_protocol::bot::{BotRunState, BotSendParams, StartedBy};
use tako_protocol::types::SessionId;

use super::{ABot, DONE, LOADS, START, Setup, id};

const LOOK: &str = "Look at the upload test first.";
const GO: &str = "    - wait_for_file: {home}/go\n";

impl ABot {
    pub fn hears(&self, text: &str) -> SessionId {
        let params = BotSendParams {
            bot: id(),
            text: text.to_string(),
        };
        self.app.send_to_bot(&params).unwrap().run
    }

    fn goes(&self) {
        fs::write(self.takod.home().join("go"), "").unwrap();
    }

    fn prompt(&self, number: usize) -> String {
        let prompts = self.requests("session/prompt");
        let text = prompts[number]["params"]["prompt"][0]["text"].as_str();
        text.unwrap().to_string()
    }
}

#[test]
fn your_first_message_starts_a_bot_and_the_next_one_goes_on_in_the_same_run() {
    let writes = |file: &str| format!("    - write: {{ path: {file}, text: fixed }}\n");
    let bot = ABot::with(Setup {
        steps: &format!("{START}{}{DONE}", writes("fix.txt")),
        ..Setup::default()
    });

    let first = bot.hears(LOOK);

    let done = bot.until(|run| run.state == BotRunState::Done);
    assert_eq!(done.run, first);
    let text = LOOK.to_string();
    assert_eq!(done.started_by, StartedBy::Message { text });
    let prompt = bot.prompt(0);
    assert!(prompt.contains("Fix the flaky test."), "{prompt}");
    assert!(prompt.contains(LOOK), "{prompt}");

    bot.says(
        &format!("{LOADS}{}{GO}{DONE}", writes("test.txt"))
            .replace("{home}", &bot.takod.home().display().to_string()),
    );
    let second = bot.hears("Add a test too.");

    assert_eq!(second, first);
    let works = bot.runs().remove(0);
    assert_eq!((works.state, works.report), (BotRunState::Working, None));
    bot.goes();
    let done = bot.until(|run| run.state == BotRunState::Done);
    assert_eq!(bot.runs().len(), 1);
    assert_eq!(done.report.as_deref(), Some("Fixed the flaky test."));
    assert_eq!(bot.requests("session/prompt").len(), 2);
    assert_eq!(bot.prompt(1), "Add a test too.");
    let branch = done.work.unwrap().branch.unwrap();
    for file in ["fix.txt", "test.txt"] {
        let shown = git(bot.repo.path(), &["show", &format!("{branch}:{file}")]);
        assert_eq!(shown, "fixed");
    }
}

#[test]
fn a_message_while_a_bot_works_comes_after_its_turn_and_before_its_end() {
    let says_it_is_done = "    - call_tool: { name: done, arguments: { report: Too early. } }\n    - end_turn\n    - expect: session/prompt\n";
    let bot = ABot::with(Setup {
        steps: &format!("{START}{GO}{says_it_is_done}{DONE}"),
        ..Setup::default()
    });
    let run = bot.hears(LOOK);
    bot.until_it_has_a_prompt();

    assert_eq!(bot.hears("Use main."), run);
    bot.goes();

    let done = bot.until(|run| run.state != BotRunState::Working);
    assert_eq!(done.state, BotRunState::Done, "{:?}", done.why);
    assert_eq!(done.report.as_deref(), Some("Fixed the flaky test."));
    assert_eq!(bot.prompt(1), "Use main.");
    assert_eq!(bot.runs().len(), 1);
}

#[test]
fn a_message_to_a_stuck_bot_is_the_answer() {
    let asks =
        "    - call_tool: { name: ask, arguments: { question: Which branch? } }\n    - end_turn\n";
    let bot = ABot::with(Setup {
        steps: &format!("{START}{asks}"),
        ..Setup::default()
    });
    let stuck = bot.run_to_its_end();
    assert_eq!(stuck.state, BotRunState::Stuck);
    bot.says(&format!("{LOADS}{DONE}"));

    assert_eq!(bot.hears("  Use main.\n"), stuck.run);

    bot.until(|run| run.state == BotRunState::Done);
    assert_eq!(bot.prompt(1), "Use main.");
    let facts = bot.memory("facts");
    assert_eq!(fs::read_dir(facts).unwrap().count(), 1);
}

#[test]
fn a_bot_gets_no_empty_message() {
    let bot = ABot::with(Setup::default());
    let empty = BotSendParams {
        bot: id(),
        text: " \n".to_string(),
    };
    let error = rpc_error(bot.app.send_to_bot(&empty));
    assert_eq!(error.message, "Write a message first.");
    assert!(bot.runs().is_empty());
}
