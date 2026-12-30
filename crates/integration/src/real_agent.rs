use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use tako_protocol::Client;
use tako_protocol::agent::AgentState;
use tako_protocol::permission::PermissionAsked;
use takod::Config;
use takod::agents::env::AgentEnvSetup;
use takod::agents::installer::NpmInstaller;

use crate::arms::Arms;
use crate::git::{git, new_repo};

const SAMPLE_REPO: &str = "fixtures/sample-repo";
const LONGEST_FETCH: Duration = Duration::from_secs(5 * 60);
const POLL: Duration = Duration::from_millis(500);
const SAFE_COMMANDS: [&str; 13] = [
    "npm test",
    "npm run test",
    "node --test",
    "git status",
    "git diff",
    "git log",
    "git show",
    "ls",
    "cat ",
    "head ",
    "tail ",
    "wc ",
    "grep ",
];
const SAFE_PAGES: [&str; 2] = [
    "https://nodejs.org/",
    "https://raw.githubusercontent.com/nodejs/node/",
];
const CHAINS_COMMANDS: [&str; 8] = [";", "&", "|", "`", "$(", ">", "<", "\n"];

pub fn sample_repo() -> tempfile::TempDir {
    let repo = new_repo();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join(SAMPLE_REPO);
    for file in [
        "README.md",
        "package.json",
        "src/queue.js",
        "src/retry.js",
        "test/queue.test.js",
    ] {
        let copy = repo.path().join(file);
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(sample.join(file), copy).unwrap();
    }
    commit_as("Sam Lee", repo.path(), "src/retry.js", "Add retry");
    commit_as("Ana Lima", repo.path(), ".", "Add the queue");
    repo
}

fn commit_as(name: &str, repo: &Path, files: &str, title: &str) {
    let user = format!("user.name={name}");
    git(repo, &["add", files]);
    git(repo, &["-c", &user, "commit", "--quiet", "-m", title]);
}

pub fn use_your_path(config: &mut Config) {
    config.installer = Arc::new(NpmInstaller);
    config.agent_env = AgentEnvSetup {
        shell: env::var_os("SHELL").map(PathBuf::from),
        launch_path: env::var_os("PATH").unwrap_or_default(),
        user_home: env::home_dir(),
    };
}

pub fn setting(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.to_string())
}

pub fn fetch(app: &Client, agent: &str) {
    let started = Instant::now();
    loop {
        let agents = app.list_agents().unwrap().agents;
        let own = agents.into_iter().find(|listed| listed.name == agent);
        let own = own.expect("no such agent");
        match own.state {
            AgentState::Ready => return,
            AgentState::Fetching => {}
            AgentState::NeedsFetch if own.reason.is_none() => {
                app.fetch_agent(agent).unwrap();
            }
            _ => panic!("{:?}: {:?}", own.state, own.reason),
        }
        assert!(
            started.elapsed() < LONGEST_FETCH,
            "the fetch takes too long"
        );
        thread::sleep(POLL);
    }
}

pub fn answer_the_prompts(arms: &Arms) -> Vec<String> {
    let waiting = arms.app.list_permissions(Some(&arms.session)).unwrap();
    waiting
        .permissions
        .iter()
        .map(|asked| answer(&arms.app, asked))
        .collect()
}

fn answer(app: &Client, asked: &PermissionAsked) -> String {
    let text_at = |pointer: &str| {
        let text = asked.tool_call.pointer(pointer).and_then(Value::as_str);
        text.unwrap_or_default()
    };
    let command = text_at("/rawInput/command");
    let (title, page) = (text_at("/title"), text_at("/rawInput/url"));
    let is_safe = is_safe(command) || SAFE_PAGES.iter().any(|safe| page.starts_with(safe));
    let answer = if is_safe { "allowed" } else { "REFUSED" };
    app.answer_permission(&asked.permission, &option_to(is_safe, asked))
        .ok();
    format!("{} asks, {answer}: {title} {command:?}", asked.arm)
}

fn is_safe(command: &str) -> bool {
    command
        .replace("2>&1", "")
        .split(" | ")
        .all(|part| is_one_safe_command(part.trim()))
}

fn is_one_safe_command(command: &str) -> bool {
    let starts_safe = SAFE_COMMANDS.iter().any(|safe| command.starts_with(safe));
    starts_safe && !CHAINS_COMMANDS.iter().any(|chain| command.contains(chain))
}

fn option_to(allow: bool, asked: &PermissionAsked) -> String {
    let kind = if allow { "allow_once" } else { "reject_once" };
    let options = asked.options.as_array().expect("no options");
    let option = options.iter().find(|option| option["kind"] == kind);
    let id = option.and_then(|option| option["optionId"].as_str());
    id.expect("no such option").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_commands_that_read_or_test_are_safe() {
        assert!(is_safe("npm test"));
        assert!(is_safe("git diff HEAD"));
        assert!(is_safe("npm test 2>&1 | tail -20"));
        assert!(!is_safe("npm test | sh"));
        assert!(!is_safe("rm -rf src"));
        assert!(!is_safe("npm test && rm -rf src"));
        assert!(!is_safe("cat README.md > src/queue.js"));
        assert!(!is_safe("ls $(rm -rf src)"));
        assert!(!is_safe(""));
    }
}
