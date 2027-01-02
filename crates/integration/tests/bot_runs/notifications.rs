use std::sync::Arc;

use tako_integration::fake_notifier::FakeNotifier;
use tako_protocol::bot::{BotAnswerParams, BotRunState};
use tako_protocol::notifier::{About, NotificationKind, NotificationLevel};

use super::{ABot, DONE, LOADS, START, Setup, WAITS, id};

const ASKS: &str =
    "    - call_tool: { name: ask, arguments: { question: Which branch? } }\n    - end_turn\n";

struct Noticed {
    bot: ABot,
    notifier: Arc<FakeNotifier>,
}

fn with_a_notifier(steps: &str, file: &str) -> Noticed {
    let notifier = FakeNotifier::that(&[]);
    let bot = ABot::with(Setup {
        steps: &format!("{START}{steps}"),
        bot: file,
        changes: Box::new(|config| notifier.put_in(config)),
        ..Setup::default()
    });
    Noticed { bot, notifier }
}

#[test]
fn a_stuck_bot_notifies_you_until_you_answer() {
    let Noticed { bot, notifier } = with_a_notifier(ASKS, "");
    let stuck = bot.run_to_its_end();

    let posted = notifier.next();
    assert_eq!(posted.key.about(), Some(About::Bot(id())));
    assert_eq!(posted.kind, NotificationKind::Bot);
    assert_eq!(posted.title, "fix-ci is stuck");
    assert_eq!(posted.text, "Which branch?");
    assert_eq!(posted.level, NotificationLevel::Active);
    assert_eq!(posted.button, None);

    bot.says(&format!("{LOADS}{DONE}"));
    let answer = BotAnswerParams {
        run: stuck.run,
        answer: "Use main".to_string(),
    };
    bot.app.answer_bot(&answer).unwrap();
    notifier.until_cleared(&posted.key);
    let done = notifier.next();
    assert_eq!(done.key, posted.key);
    assert_eq!(done.title, "fix-ci is done");
    assert_eq!(done.text, "Fixed the flaky test.");
    assert_eq!(notifier.times_opened(), 1);
}

#[test]
fn a_bot_that_reports_in_tako_doesnt_notify_you_when_its_done() {
    let Noticed { bot, notifier } = with_a_notifier(DONE, "reports: tako\n");
    assert_eq!(bot.run_to_its_end().state, BotRunState::Done);
    notifier.stays_quiet();
    bot.says(&format!("{START}{ASKS}"));
    bot.run_to_its_end();
    assert_eq!(notifier.next().title, "fix-ci is stuck");
}

#[test]
fn a_bot_you_stop_doesnt_notify_you() {
    let Noticed { bot, notifier } = with_a_notifier(WAITS, "");
    bot.app.run_bot(&id()).unwrap();
    bot.until_it_has_a_prompt();
    bot.app.stop_bot(&id()).unwrap();
    bot.until(|run| run.state == BotRunState::Stopped);
    notifier.stays_quiet();
    assert_eq!(notifier.times_opened(), 0);
}
