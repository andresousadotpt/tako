use std::sync::Arc;

use tako_integration::arms::rpc_error;
use tako_integration::git::git;
use tako_platform::secrets::SecretStore;
use tako_protocol::bot::BotRunState;
use tako_protocol::bot::setup::{ChangeFactParams, ForgetFactParams};
use tako_testkit::MemorySecretStore;

use super::memory::{FACT, remembers};
use super::{ABot, DONE, LOADS, START, Setup, WAITS, id};

const WAITS_FOR_ISSUES: &str =
    "trigger:\n    webhook:\n        from: github\n        events: [issues]\n";
const WRITES: &str = "    - write: { path: fix.txt, text: fixed }\n";

#[test]
fn a_deleted_bot_leaves_only_its_branches() {
    let secrets = Arc::new(MemorySecretStore::new());
    let bot = ABot::with(Setup {
        steps: &format!("{START}{WRITES}{}{DONE}", remembers("Saved")),
        bot: WAITS_FOR_ISSUES,
        secrets: Arc::clone(&secrets) as _,
        ..Setup::default()
    });
    let webhook = bot.app.list_bots().unwrap().bots.remove(0).webhook;
    let secret = webhook.unwrap().secret;
    secrets.set(&secret, "example-secret").unwrap();
    bot.run_to_its_end();
    bot.until_no_bot_works();
    bot.says(&format!("{LOADS}{WAITS}"));
    bot.hears("Look at it again.");
    bot.until_it_has_prompts(2);
    let works = bot.runs().remove(0);
    assert_eq!(works.state, BotRunState::Working);
    let work = works.work.unwrap();
    assert!(work.folder.exists() && bot.memory("facts").exists());

    bot.app.delete_bot(&id()).unwrap();

    assert!(bot.app.list_bots().unwrap().bots.is_empty());
    assert!(bot.runs().is_empty());
    let home = bot.takod.home();
    assert!(!home.join("bots/fix-ci.md").exists());
    assert!(!home.join("memory/fix-ci").exists() && !work.folder.exists());
    assert!(!secrets.contains(&secret).unwrap());
    let branch = work.branch.unwrap();
    let kept = git(bot.repo.path(), &["show", &format!("{branch}:fix.txt")]);
    assert_eq!(kept, "fixed");
    assert_eq!(bot.app.status().unwrap().bots, 0);
}

#[test]
fn you_change_and_forget_what_a_bot_knows() {
    let bot = ABot::with(Setup {
        steps: &format!("{START}{}{DONE}", remembers("Saved")),
        ..Setup::default()
    });
    bot.run_to_its_end();
    let change = ChangeFactParams {
        bot: id(),
        fact: FACT.to_string(),
        description: "Uploads and the timer".to_string(),
        text: "Use the fake clock.".to_string(),
    };

    bot.app.change_bot_fact(&change).unwrap();

    let known = bot.memory_now().facts.remove(0);
    assert_eq!(known.description, "Uploads and the timer");
    assert_eq!(known.text, "Use the fake clock.");
    let empty = ChangeFactParams {
        text: " ".to_string(),
        ..change
    };
    assert!(bot.app.change_bot_fact(&empty).is_err());
    let forget = ForgetFactParams {
        bot: id(),
        fact: FACT.to_string(),
    };
    bot.app.forget_bot_fact(&forget).unwrap();
    assert!(bot.memory_now().facts.is_empty());
    let gone = rpc_error(bot.app.forget_bot_fact(&forget));
    assert_eq!(gone.message, "The bot doesn't know this fact anymore.");
}
