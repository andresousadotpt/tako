use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use tako::{Cli, EXIT_FAILED, EXIT_OK};
use tako_integration::git::{git, new_repo};
use tako_integration::{TestTakod, WAIT};
use tako_protocol::Client;
use tako_protocol::bot::{Bot, BotContent, BotId, BotTrigger};
use tako_protocol::storage::RepoId;
use tako_protocol::types::ClientKind;

const REPO: &str = "github.com/acme/api";
const POLL: Duration = Duration::from_millis(20);

fn bot(name: &str, fields: &str) -> String {
    format!("---\nname: {name}\n{fields}---\n\nWatch my open PRs.\n")
}

fn write(folder: &Path, name: &str, text: &str) -> PathBuf {
    fs::create_dir_all(folder).unwrap();
    let path = folder.join(format!("{name}.md"));
    fs::write(&path, text).unwrap();
    path
}

fn repo_with_a_bot(app: &Client, name: &str, fields: &str) -> tempfile::TempDir {
    let repo = new_repo();
    let origin = format!("https://{REPO}.git");
    git(repo.path(), &["remote", "add", "origin", &origin]);
    write(&repo.path().join(".tako/bots"), name, &bot(name, fields));
    app.open_session(vec![repo.path().to_path_buf()]).unwrap();
    let start = Instant::now();
    while app.list_repos().unwrap().repos.is_empty() {
        assert!(start.elapsed() < WAIT, "tako never found the repo");
        thread::sleep(POLL);
    }
    repo
}

fn trust(app: &Client, repo: &Path) {
    let report = app.get_repo_trust(repo).unwrap();
    app.set_repo_trust(repo, &report.digest).unwrap();
}

fn trigger(bot: &Bot) -> &BotTrigger {
    match &bot.content {
        BotContent::Fields(fields) => &fields.trigger,
        BotContent::Error(error) => panic!("{}", error.message),
    }
}

fn tako(home: &Path, args: &[&str]) -> (u8, String) {
    let (mut input, mut output, mut errors): (&[u8], _, _) = (b"", Vec::new(), Vec::new());
    let mut cli = Cli {
        home: home.to_path_buf(),
        current_folder: home.to_path_buf(),
        logs_folder: None,
        launcher: None,
        input: &mut input,
        output: &mut output,
        errors: &mut errors,
    };
    let code = tako::run(&mut cli, args.iter().map(OsString::from).collect());
    output.extend(errors);
    (code, String::from_utf8(output).unwrap())
}

#[test]
fn your_bots_say_what_starts_them() {
    let takod = TestTakod::start();
    let app = takod.connect_as(ClientKind::App);
    assert!(app.list_bots().unwrap().bots.is_empty());
    let bots = takod.home().join("bots");
    write(
        &bots,
        "pr-watcher",
        &bot(
            "pr-watcher",
            "trigger:\n    heartbeat:\n        prs: mine\n",
        ),
    );
    write(
        &bots,
        "triage",
        &bot("triage", "trigger:\n    cron: \"0 9 * * 1\"\n"),
    );

    let listed = app.list_bots().unwrap().bots;

    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|bot| bot.on && bot.id.repo.is_none()));
    assert_eq!(
        *trigger(&listed[0]),
        BotTrigger::YourPullRequests { every_ms: 60_000 }
    );
    let BotTrigger::Cron { when, next, .. } = trigger(&listed[1]) else {
        panic!("not a cron trigger");
    };
    assert_eq!(when, "Mondays at 09:00");
    assert!(next.is_some());
}

#[test]
fn a_repo_bot_waits_for_your_trust_and_then_starts_off() {
    let takod = TestTakod::start();
    let app = takod.connect_as(ClientKind::App);
    let repo = repo_with_a_bot(&app, "pr-watcher", "");

    let listed = app.list_bots().unwrap();
    assert!(listed.bots.is_empty());
    assert_eq!(listed.not_trusted[0].repo, RepoId(REPO.to_string()));
    assert_eq!(listed.not_trusted[0].count, 1);

    trust(&app, repo.path());

    let listed = app.list_bots().unwrap();
    assert!(listed.not_trusted.is_empty());
    assert_eq!(
        listed.bots[0].id,
        BotId {
            repo: Some(RepoId(REPO.to_string())),
            name: "pr-watcher".to_string(),
        }
    );
    assert!(!listed.bots[0].on);
}

#[test]
fn a_bot_that_reads_text_from_others_fails_its_check_in_full_access() {
    let takod = TestTakod::start();
    let fields = "mode: full-access\nmcp: [gmail]\n";
    let path = write(&takod.home().join("bots"), "inbox", &bot("inbox", fields));
    let (code, printed) = tako(takod.home(), &["check"]);
    assert_eq!(code, EXIT_FAILED);
    let error = format!(
        "{}:3: error: This bot reads text from other people, so it can't use Full access.",
        path.display()
    );
    assert!(printed.contains(&error), "{printed}");
}

#[test]
fn tako_bot_list_prints_each_bot() {
    let takod = TestTakod::start();
    let (code, printed) = tako(takod.home(), &["bot", "list"]);
    assert_eq!(code, EXIT_OK);
    assert!(printed.starts_with("No bots yet."), "{printed}");

    let bots = takod.home().join("bots");
    let broken = write(&bots, "stale", &bot("stale", "loop: careful\n"));
    write(&bots, "helper", &bot("helper", ""));
    let app = takod.connect_as(ClientKind::App);
    let repo = repo_with_a_bot(&app, "pr-watcher", "");
    let folder = app.list_repos().unwrap().repos[0].folders[0].clone();

    let (_, before) = tako(takod.home(), &["bot", "list"]);
    trust(&app, repo.path());
    let (_, after) = tako(takod.home(), &["bot", "list"]);

    let yours = format!(
        "helper (global): starts when you ask it\nstale (global): {}:3:1: error: No loop is named careful.\n",
        broken.display()
    );
    let folder = folder.display();
    assert_eq!(
        before,
        format!("{yours}{folder} has 1 bot. Trust the repo in tako to use them.\n")
    );
    assert_eq!(after, format!("{yours}pr-watcher in {folder}: off\n"));
}
