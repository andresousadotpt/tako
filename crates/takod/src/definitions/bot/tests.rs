use std::fs;
use std::time::Duration;

use serde_json::json;

use super::*;

const PR_WATCHER: &str = "---
name: pr-watcher
face: robot
trigger:
    heartbeat:
        prs: mine
loop: feature
knowledge: [library, docs/runbooks]
mcp: [sentry]
mode: ask
permissions:
    allow:
        - run(npm test *)
        - edit(src/**)
        - mcp(sentry/get_issue)
reports: notification
---

Watch my open PRs until each one is merged.

When CI fails, find out why.
";

fn read(text: &str) -> Result<Bot, FileError> {
    parse(Path::new("pr-watcher.md"), text)
}

fn with(fields: &str) -> Result<Bot, FileError> {
    read(&format!("---\nname: pr-watcher\n{fields}---\nWatch.\n"))
}

fn mistake(fields: &str) -> (Option<u64>, String) {
    let error = with(fields).unwrap_err();
    (error.line, error.message)
}

#[test]
fn reads_the_example_of_adr_0018() {
    let allow = ["run(npm test *)", "edit(src/**)", "mcp(sentry/get_issue)"];
    assert_eq!(
        read(PR_WATCHER).unwrap(),
        Bot {
            name: "pr-watcher".to_string(),
            face: Face::Robot,
            trigger: Trigger::Heartbeat(Heartbeat {
                watches: Watches::YourPullRequests,
                every: Duration::from_mins(1),
            }),
            repos: Vec::new(),
            loop_name: Some("feature".to_string()),
            knowledge: Knowledge {
                library: true,
                notes: false,
                paths: vec!["docs/runbooks".to_string()],
            },
            mcp: vec!["sentry".to_string()],
            mode: PermissionMode::Ask,
            permissions: json!({"allow": allow}),
            reports: Some(Reports::Notification),
            goal: "Watch my open PRs until each one is merged.\n\nWhen CI fails, find out why."
                .to_string(),
        }
    );
}

#[test]
fn a_bot_with_only_a_name_starts_when_you_chat_with_it() {
    let bot = with("").unwrap();
    assert_eq!(bot.trigger, Trigger::You);
    assert_eq!(bot.mode, PermissionMode::Ask);
    assert_eq!(bot.face, Face::Initials);
    assert!(bot.knowledge.library);
    assert!(!bot.knowledge.notes);
    assert_eq!(bot.reads_text_from_others(), None);
}

#[test]
fn knowledge_holds_only_what_the_file_names() {
    let bot = with("knowledge: [notes]\n").unwrap();
    assert!(bot.knowledge.notes);
    assert!(!bot.knowledge.library);
}

#[test]
fn reads_each_trigger() {
    let trigger = |lines: &str| with(&format!("trigger:\n{lines}")).unwrap().trigger;
    let Trigger::Cron(cron) = trigger("    cron: \"0 9 * * 1\"\n") else {
        panic!("not a cron trigger");
    };
    assert_eq!(cron.words(), "Mondays at 09:00");
    assert_eq!(
        trigger("    heartbeat:\n        run: ./scripts/status.sh\n        every: 5m\n"),
        Trigger::Heartbeat(Heartbeat {
            watches: Watches::Command("./scripts/status.sh".to_string()),
            every: Duration::from_mins(5),
        })
    );
    assert_eq!(
        trigger("    webhook:\n        from: github\n        events: [issue_comment, check_run]\n"),
        Trigger::Webhook {
            events: vec!["issue_comment".to_string(), "check_run".to_string()]
        }
    );
}

#[test]
fn a_wrong_trigger_shows_its_line() {
    let cases = [
        (
            "trigger:\n    cron: 0 9 * * 8\n",
            4,
            "tako can't read \"8\". A day of the week is 0 to 7.",
        ),
        (
            "trigger:\n    cron: 0 9 * * 1\n    webhook: {}\n",
            3,
            "A bot has one trigger: cron, heartbeat, or webhook.",
        ),
        (
            "trigger:\n    heartbeat:\n        prs: mine\n        every: 30s\n",
            6,
            "every is at least 1m.",
        ),
        (
            "trigger:\n    heartbeat:\n        prs: mine\n        every: often\n",
            6,
            "\"often\" isn't a time. Write it like 5m, 2h, or 1d.",
        ),
        (
            "trigger:\n    heartbeat:\n        prs: all\n",
            5,
            "prs can only be mine.",
        ),
        (
            "trigger:\n    heartbeat:\n        every: 5m\n",
            4,
            "A heartbeat checks one thing. Use prs: mine, or run with a command.",
        ),
        (
            "trigger:\n    heartbeat:\n        comand: ls\n",
            5,
            "\"comand\" isn't a field of heartbeat. If the file needs a newer tako, update tako.",
        ),
        (
            "trigger:\n    webhook:\n        from: gitlab\n        events: [push]\n",
            5,
            "A webhook needs from: github. Others come later.",
        ),
        (
            "trigger:\n    webhook:\n        from: github\n        events: []\n",
            6,
            "A webhook needs events, like [issue_comment, check_run].",
        ),
    ];
    for (fields, line, message) in cases {
        assert_eq!(mistake(fields), (Some(line), message.to_string()));
    }
}

#[test]
fn a_bot_that_reads_text_from_others_cant_act_without_you() {
    let from_outside = [
        "trigger:\n    heartbeat:\n        prs: mine\n",
        "trigger:\n    webhook:\n        from: github\n        events: [push]\n",
        "mcp: [gmail]\n",
    ];
    for fields in from_outside {
        for mode in ["auto-review", "full-access"] {
            let (line, message) = mistake(&format!("mode: {mode}\n{fields}"));
            assert_eq!(line, Some(3));
            assert!(message.starts_with("This bot reads text from other people"));
        }
        assert!(with(&format!("mode: accept-edits\n{fields}")).is_ok());
    }
    assert!(with("mode: full-access\ntrigger:\n    cron: 0 9 * * 1\n").is_ok());
}

#[test]
fn a_wrong_field_says_what_it_takes() {
    let cases = [
        (
            "mode: auto\n",
            "\"auto\" isn't a mode. Use read-only, ask, accept-edits, auto-review, or full-access.",
        ),
        ("reports: email\n", "reports must be notification or tako."),
        ("mcp: sentry\n", "mcp must be a list, like [sentry]."),
        ("repos: [api]\n", "\"api\" must start with ~/ or /."),
        (
            "face: ../me.png\n",
            "\"../me.png\" isn't a face. Use robot, cat, ghost, frog, initials, or an image next to the bot's file, like faces/me.png.",
        ),
        (
            "model: sonnet\n",
            "A bot sets no model. It uses your default. Remove this field.",
        ),
    ];
    for (fields, message) in cases {
        assert_eq!(mistake(fields), (Some(3), message.to_string()));
    }
}

#[test]
fn a_rule_that_tako_cant_read_shows_its_line() {
    let (line, _) = mistake("permissions:\n    allow:\n        - rum(npm test)\n");
    assert_eq!(line, Some(5));
}

#[test]
fn a_bot_needs_a_goal_and_a_name_that_is_free() {
    let error = read("---\nname: pr-watcher\n---\n\n").unwrap_err();
    assert_eq!(
        error.message,
        "The bot needs a goal. Write it under the frontmatter."
    );
    let error = parse(Path::new("local.md"), "---\nname: local\n---\nGo.\n").unwrap_err();
    assert_eq!(
        error.message,
        "A bot can't be named local. tako uses that name for its own folders."
    );
}

#[test]
fn a_repo_bot_stays_in_its_repo() {
    let home = tempfile::tempdir().unwrap();
    let repo = tempfile::tempdir().unwrap();
    let folder = repo.path().join(".tako/bots");
    fs::create_dir_all(&folder).unwrap();
    let write = |name: &str, field: &str| {
        let text = format!("---\nname: {name}\n{field}\n---\nGo.\n");
        fs::write(folder.join(format!("{name}.md")), text).unwrap();
    };
    write("a", "repos: [~/repos/web]");
    write("b", "knowledge: [../secrets]");
    write("c", "knowledge: [docs/runbooks]");
    let files = in_a_repo(home.path(), repo.path(), RepoOrFolder::Repo);
    let why = |at: usize| files[at].read.as_ref().unwrap_err().message.clone();
    assert_eq!(why(0), "A repo bot works in its own repo. Remove repos.");
    assert!(why(1).starts_with("\"../secrets\" isn't in the repo."));
    assert!(files[2].read.is_ok());
}

#[test]
fn your_bot_names_full_paths() {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir(home.path().join("bots")).unwrap();
    let text = "---\nname: a\nknowledge: [docs/runbooks]\n---\nGo.\n";
    fs::write(home.path().join("bots/a.md"), text).unwrap();
    let error = yours(home.path()).remove(0).read.unwrap_err();
    assert_eq!(error.message, "\"docs/runbooks\" must start with ~/ or /.");
    assert_eq!(error.line, Some(3));
}

#[test]
fn a_bot_names_a_loop_that_runs_where_it_works() {
    let home = tempfile::tempdir().unwrap();
    let repo = tempfile::tempdir().unwrap();
    let write = |folder: &Path, name: &str, text: &str| {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join(name), text).unwrap();
    };
    let bot = |name: &str, runs: &str| format!("---\nname: {name}\nloop: {runs}\n---\nGo.\n");
    let careful = "name: careful\nstages:\n    - stage: review\n      arms: [reviewer]\n";
    write(&repo.path().join(".tako/loops"), "careful.yaml", careful);
    write(
        &repo.path().join(".tako/bots"),
        "a.md",
        &bot("a", "careful"),
    );
    write(&home.path().join("bots"), "a.md", &bot("a", "careful"));
    write(&home.path().join("bots"), "b.md", &bot("b", "feature"));
    write(&home.path().join("bots"), "c.md", &bot("c", "debug"));

    let in_the_repo = in_a_repo(home.path(), repo.path(), RepoOrFolder::Repo);
    assert!(in_the_repo[0].read.is_ok());
    let yours = yours(home.path());
    let error = yours[0].read.as_ref().unwrap_err();
    assert_eq!(error.message, "No loop is named careful.");
    assert_eq!(error.line, Some(3));
    assert!(yours[1].read.is_ok());
    let error = yours[2].read.as_ref().unwrap_err();
    assert_eq!(
        error.message,
        "The debug loop has a check that only you can pass, so a bot can't run it."
    );
    assert_eq!(error.line, Some(3));
}
