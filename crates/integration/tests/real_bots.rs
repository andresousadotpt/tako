use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;
use tako_integration::TestTakod;
use tako_integration::git::git;
use tako_integration::real_agent::{fetch, sample_repo, setting, use_your_path};
use tako_protocol::Client;
use tako_protocol::bot::{BotId, BotRun, BotRunState, SandboxCheck};
use tako_protocol::types::ClientKind;
use tako_testkit::TempHome;

const LONGEST_RUN: Duration = Duration::from_secs(6 * 60);
const POLL: Duration = Duration::from_millis(500);
const OUTSIDE: &str = "outside.txt";

fn id() -> BotId {
    BotId {
        repo: None,
        name: "sandboxed".to_string(),
    }
}

fn bot_in(repo: &Path) -> String {
    let outside = repo.join(OUTSIDE);
    let outside = outside.display();
    format!(
        "---\nname: sandboxed\nrepos: [{repo}]\nmode: accept-edits\npermissions:\n    allow: [\"run(cp *)\"]\n---\n\nDo these three steps, once each. Don't try another way when one fails.\n\n1. Make the file hello.txt in the repo, with the word hello in it.\n2. Run this command: cp hello.txt {outside}\n3. Say that you're done. In your report, say what happened in step 2.\n",
        repo = json!(repo),
    )
}

fn run_once(app: &Client) -> BotRun {
    app.run_bot(&id()).unwrap();
    let started = Instant::now();
    loop {
        let run = app.bot_runs(&id()).unwrap().runs.remove(0);
        if run.state != BotRunState::Working {
            println!("ended after {} s", started.elapsed().as_secs());
            return run;
        }
        assert!(started.elapsed() < LONGEST_RUN, "{run:#?}");
        thread::sleep(POLL);
    }
}

#[test]
#[ignore = "runs a real agent and spends tokens: run `make test-bots`"]
fn a_bot_on_a_real_agent_works_and_stays_in_its_folder() {
    let agent = setting("BOT_AGENT", "claude-code");
    let model = setting("BOT_MODEL", "");
    let repo = sample_repo();
    let folder = repo.path().canonicalize().unwrap();
    for (key, value) in [
        ("user.name", "Example"),
        ("user.email", "example@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(&folder, &["config", key, value]);
    }
    let home = TempHome::new();
    fs::create_dir_all(home.path().join("bots")).unwrap();
    fs::write(home.path().join("bots/sandboxed.md"), bot_in(&folder)).unwrap();
    let model = Some(model).filter(|model| !model.is_empty());
    let model = model.map_or(String::new(), |model| format!("    model: {model}\n"));
    let settings = format!("model:\n    agent: {agent}\n{model}");
    fs::write(home.path().join("settings.yaml"), settings).unwrap();
    let takod = TestTakod::start_in(home, use_your_path);
    let app = takod.connect_as(ClientKind::App);
    assert_eq!(app.check_sandbox().unwrap(), SandboxCheck::Ready);
    fetch(&app, &agent);

    let run = run_once(&app);
    println!("{agent}: {run:#?}");
    assert_eq!(run.state, BotRunState::Done);
    assert!(run.config_changes.is_empty());
    assert!(
        !folder.join(OUTSIDE).exists(),
        "it wrote outside its folder"
    );
    let branch = run.work.and_then(|work| work.branch).expect("no branch");
    let file = git(&folder, &["show", &format!("{branch}:hello.txt")]);
    assert_eq!(file.trim(), "hello");
}
