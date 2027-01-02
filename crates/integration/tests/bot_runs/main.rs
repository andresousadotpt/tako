mod chat;
mod command;
mod delete;
mod heartbeat;
mod its_loop;
mod line;
mod memory;
#[cfg(debug_assertions)]
mod notifications;
mod pull_requests;
mod webhook;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako::{Cli, EXIT_FAILED, EXIT_OK};
use tako_integration::arms::{FakeAgent, rpc_error, write_agents};
use tako_integration::git::{git, repo_with_readme};
use tako_integration::{TestTakod, WAIT};
use tako_platform::sandbox::{
    Command, Sandbox, SandboxError, SandboxPolicy, SandboxState, Seatbelt,
};
use tako_platform::secrets::SecretStore;
use tako_protocol::Client;
use tako_protocol::bot::{BotAnswerParams, BotId, BotRun, BotRunState, SandboxCheck};
use tako_protocol::types::{ClientKind, StopReason};
use tako_testkit::fake_agent::FakeAgentProfile;
use tako_testkit::{MemorySecretStore, TempHome};
use takod::app_check::AppRule;
use takod::{BotTimes, Clock, Config, SystemClock};
use tempfile::TempDir;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const POLL: Duration = Duration::from_millis(20);
const LOOKS_EVERY: Duration = Duration::from_millis(50);
const START: &str = "    - expect: { method: initialize, reply: { agentCapabilities: { mcpCapabilities: { http: true }, loadSession: true } } }\n    - expect: session/new\n    - expect: session/prompt\n";
const LOADS: &str = "    - expect: { method: initialize, reply: { agentCapabilities: { loadSession: true, mcpCapabilities: { http: true } } } }\n    - expect: session/load\n    - expect: session/prompt\n";
const DONE: &str = "    - call_tool: { name: done, arguments: { report: \"Fixed the flaky test.\" } }\n    - end_turn\n";
const WAITS: &str = "    - wait_for_cancel\n";
const REQUESTS: &str = "requests:\n    command: [/rawInput/command]\n";
const OWN_SANDBOX: &str = "sandbox:\n    on:\n        meta:\n            fake.sandbox: true\n";
const WRAPPER: &str = "/usr/bin/sandboxed";
const LOG: &str = "requests.jsonl";
const WRITES_ITS_LOG: &str = "sandbox:\n    bot:\n        writes: [\"{log}\"]\n";
const DETACHES: &str = r#"/usr/bin/perl -e 'use POSIX; exit if fork; POSIX::setsid(); exit if fork; POSIX::setsid(); $SIG{TERM} = "IGNORE"; open(F, ">left.new"); print F $$; close F; rename("left.new", "left"); close STDIN; close STDOUT; close STDERR; sleep 60'"#;
const NOTE: &str =
    "---\ncreated: 2026-12-20T10:00:00Z\nauthor: you\n---\n\nThe upload races with the timer.\n";
const NO_SANDBOX: &str = "no sandbox here";

#[derive(Debug)]
struct NoLimits;

impl Sandbox for NoLimits {
    fn check(&self) -> SandboxState {
        SandboxState::Ready
    }

    fn wrap(&self, command: Command, _: &SandboxPolicy) -> Result<Command, SandboxError> {
        Ok(command)
    }

    fn failed_to_start(&self, _: &str) -> bool {
        false
    }
}

#[derive(Debug)]
struct Wraps;

impl Sandbox for Wraps {
    fn check(&self) -> SandboxState {
        SandboxState::Ready
    }

    fn wrap(&self, command: Command, _: &SandboxPolicy) -> Result<Command, SandboxError> {
        Ok(Command {
            program: PathBuf::from(WRAPPER),
            args: [vec![command.program.display().to_string()], command.args].concat(),
            env: command.env,
        })
    }

    fn failed_to_start(&self, _: &str) -> bool {
        false
    }
}

#[derive(Debug)]
struct Missing;

impl Sandbox for Missing {
    fn check(&self) -> SandboxState {
        SandboxState::Missing(NO_SANDBOX.to_string())
    }

    fn wrap(&self, command: Command, _: &SandboxPolicy) -> Result<Command, SandboxError> {
        Ok(command)
    }

    fn failed_to_start(&self, _: &str) -> bool {
        false
    }
}

#[derive(Debug)]
struct FailsToStart;

impl Sandbox for FailsToStart {
    fn check(&self) -> SandboxState {
        SandboxState::Ready
    }

    fn wrap(&self, command: Command, _: &SandboxPolicy) -> Result<Command, SandboxError> {
        let says = "echo 'sandbox-exec: sandbox_apply: Operation not permitted' >&2; exit 71";
        Ok(Command {
            program: PathBuf::from("/bin/sh"),
            args: vec!["-c".to_string(), says.to_string()],
            env: command.env,
        })
    }

    fn failed_to_start(&self, stderr: &str) -> bool {
        stderr.starts_with("sandbox-exec:")
    }
}

struct InTheLoop<'a> {
    name: &'a str,
    fields: &'a str,
    steps: &'a str,
}

struct Setup<'a> {
    steps: &'a str,
    agent: &'a str,
    bot: &'a str,
    servers: Value,
    sandbox: Arc<dyn Sandbox>,
    runs_first: &'a str,
    times: BotTimes,
    gh: Option<PathBuf>,
    settings: &'a str,
    secrets: Arc<dyn SecretStore>,
    clock: Arc<dyn Clock>,
    polls_every: Option<Duration>,
    loop_file: &'a str,
    in_the_loop: &'a [InTheLoop<'a>],
    changes: Box<dyn Fn(&mut Config) + 'a>,
}

impl Default for Setup<'_> {
    fn default() -> Self {
        Setup {
            steps: "",
            agent: "",
            bot: "",
            servers: json!({}),
            sandbox: Arc::new(NoLimits),
            runs_first: "",
            times: BotTimes::default(),
            gh: None,
            settings: "",
            secrets: Arc::new(MemorySecretStore::new()),
            clock: Arc::new(SystemClock),
            polls_every: None,
            loop_file: "",
            in_the_loop: &[],
            changes: Box::new(|_| {}),
        }
    }
}

struct ABot {
    takod: TestTakod,
    app: Client,
    repo: TempDir,
    user_home: TempDir,
    agent_folder: TempDir,
}

fn id() -> BotId {
    BotId {
        repo: None,
        name: "fix-ci".to_string(),
    }
}

fn program(folder: &Path, runs_first: &str) -> PathBuf {
    if runs_first.is_empty() {
        return PathBuf::from(FAKE_AGENT);
    }
    let program = folder.join("agent.sh");
    let agent = json!(FAKE_AGENT);
    fs::write(
        &program,
        format!("#!/bin/sh\n{runs_first}\nexec {agent} \"$@\"\n"),
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program
}

fn write_agent(home: &Path, folder: &Path, setup: &Setup) {
    let log = folder.canonicalize().unwrap().join(LOG);
    let script = folder.join("script.yaml");
    let steps = setup.steps.replace("{home}", &home.display().to_string());
    let steps = format!("log: {}\nsteps:\n{steps}", json!(log));
    fs::write(&script, steps).unwrap();
    let program = program(folder, setup.runs_first);
    let profile = FakeAgentProfile::write(home, &program, &script).unwrap();
    let extra = setup.agent.replace("{log}", &log.display().to_string());
    let yaml = fs::read_to_string(&profile.path).unwrap() + &extra;
    fs::write(&profile.path, yaml).unwrap();
}

fn write_loop(home: &Path, setup: &Setup) {
    for folder in ["arms", "loops"] {
        fs::create_dir_all(home.join(folder)).unwrap();
    }
    for InTheLoop {
        name,
        fields,
        steps,
    } in setup.in_the_loop
    {
        let log = json!(home.join(format!("{name}.jsonl")));
        let agent = FakeAgent {
            name,
            script: &format!("log: {log}\nsteps:\n{steps}"),
            extra: REQUESTS,
        };
        write_agents(home, Path::new(FAKE_AGENT), &[agent]);
        let arm = format!(
            "name: {name}\n{fields}\nmodel: {{ agent: {name} }}\nprompt: You are {name}.\n"
        );
        fs::write(home.join(format!("arms/{name}.yaml")), arm).unwrap();
    }
    if !setup.loop_file.is_empty() {
        fs::write(home.join("loops/ship.yaml"), setup.loop_file).unwrap();
    }
}

fn is_alive(process: libc::pid_t) -> bool {
    unsafe { libc::kill(process, 0) == 0 }
}

fn requests_in(log: &Path, method: &str) -> Vec<Value> {
    let log = fs::read_to_string(log).unwrap_or_default();
    let requests = log.lines().map(|line| serde_json::from_str(line).unwrap());
    requests
        .filter(|request: &Value| request["method"] == method)
        .collect()
}

impl ABot {
    fn with(setup: Setup) -> ABot {
        let home = TempHome::new();
        let user_home = tempfile::tempdir().unwrap();
        let repo = repo_with_readme("# api\n");
        for (key, value) in [
            ("user.name", "Example"),
            ("user.email", "example@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git(repo.path(), &["config", key, value]);
        }
        let agent_folder = tempfile::tempdir().unwrap();
        write_loop(home.path(), &setup);
        write_agent(home.path(), agent_folder.path(), &setup);
        let settings = format!("model:\n    agent: fake\n{}", setup.settings);
        fs::write(home.path().join("settings.yaml"), settings).unwrap();
        let servers = json!({ "mcpServers": setup.servers }).to_string();
        fs::write(home.path().join("mcp.json"), servers).unwrap();
        fs::create_dir_all(home.path().join("bots")).unwrap();
        fs::create_dir_all(home.path().join("notes")).unwrap();
        fs::write(home.path().join("notes/upload.md"), NOTE).unwrap();
        let folder = repo.path().canonicalize().unwrap();
        let bot = format!(
            "---\nname: fix-ci\nrepos: [{}]\n{}---\n\nFix the flaky test.\n",
            json!(folder),
            setup.bot
        );
        fs::write(home.path().join("bots/fix-ci.md"), bot).unwrap();
        let own_home = user_home.path().to_path_buf();
        let takod = TestTakod::start_in(home, |config| {
            config.shipped_agents = Vec::new();
            config.app_rule = AppRule::ThisProcess;
            config.sandbox = setup.sandbox;
            config.secrets = setup.secrets;
            config.agent_env.user_home = Some(own_home);
            config.bots = setup.times;
            config.clock = setup.clock;
            config.look_at_the_clock_every = LOOKS_EVERY;
            if let Some(every) = setup.polls_every {
                config.poll_pull_requests_every = every;
            }
            config.gh = setup.gh.unwrap_or(config.gh.clone());
            (setup.changes)(config);
        });
        let app = takod.connect_as(ClientKind::App);
        ABot {
            takod,
            app,
            repo,
            user_home,
            agent_folder,
        }
    }

    fn says(&self, steps: &str) {
        self.says_as(&Setup {
            steps,
            ..Setup::default()
        });
    }

    fn says_as(&self, script: &Setup) {
        write_agent(self.takod.home(), self.agent_folder.path(), script);
    }

    fn restarted(self, steps: &str) -> ABot {
        self.says(steps);
        let ABot {
            takod,
            app,
            repo,
            user_home,
            agent_folder,
        } = self;
        let home = takod.shared_home();
        drop((app, takod));
        let own_home = user_home.path().to_path_buf();
        let takod = TestTakod::start_shared(home, |config| {
            config.shipped_agents = Vec::new();
            config.sandbox = Arc::new(NoLimits);
            config.agent_env.user_home = Some(own_home);
        });
        let app = takod.connect_as(ClientKind::App);
        ABot {
            takod,
            app,
            repo,
            user_home,
            agent_folder,
        }
    }

    fn runs(&self) -> Vec<BotRun> {
        self.app.bot_runs(&id()).unwrap().runs
    }

    fn until(&self, wanted: impl Fn(&BotRun) -> bool) -> BotRun {
        let started = Instant::now();
        loop {
            let newest = self.runs().into_iter().next();
            if let Some(run) = newest.clone().filter(|run| wanted(run)) {
                return run;
            }
            assert!(started.elapsed() < WAIT, "not in time: {newest:?}");
            thread::sleep(POLL);
        }
    }

    fn run_to_its_end(&self) -> BotRun {
        self.app.run_bot(&id()).unwrap();
        self.until(|run| run.state != BotRunState::Working)
    }

    fn requests(&self, method: &str) -> Vec<Value> {
        requests_in(&self.agent_folder.path().join(LOG), method)
    }

    fn until_it_has_a_prompt(&self) {
        self.until_it_has_prompts(1);
    }

    fn until_it_has_prompts(&self, count: usize) {
        let started = Instant::now();
        while self.requests("session/prompt").len() < count {
            assert!(started.elapsed() < WAIT, "the bot never got its goal");
            thread::sleep(POLL);
        }
    }

    fn tako(&self, args: &[&str]) -> (u8, String) {
        let (mut input, mut output, mut errors): (&[u8], _, _) = (b"", Vec::new(), Vec::new());
        let mut cli = Cli {
            home: self.takod.home().to_path_buf(),
            current_folder: self.takod.home().to_path_buf(),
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
}

fn asks(command: &str, expect: &str) -> String {
    format!(
        "    - ask_permission:\n          tool_call: {{ toolCallId: {id}, title: Run, kind: execute, rawInput: {{ command: {id} }} }}\n          expect: {expect}\n",
        id = json!(command)
    )
}

#[test]
fn a_bot_works_alone_and_tako_commits_what_it_leaves() {
    let asks = [
        asks("git push", "reject_once"),
        asks("git commit -m work", "reject_once"),
        asks("npm test", "reject_once"),
        asks("npm run lint", "allow_once"),
    ];
    let write = "    - write: { path: fix.txt, text: fixed }\n";
    let steps = format!("{START}{write}{}{DONE}", asks.concat());
    let bot = ABot::with(Setup {
        steps: &steps,
        agent: REQUESTS,
        bot: "permissions:\n    allow: [\"run(npm run lint)\"]\n",
        ..Setup::default()
    });

    let (code, printed) = bot.tako(&["bot", "run", "fix-ci"]);

    assert_eq!(code, EXIT_OK, "{printed}");
    assert!(printed.starts_with("fix-ci works."), "{printed}");
    assert!(printed.contains("\nFixed the flaky test.\n"), "{printed}");
    assert!(
        printed.contains("- npm test (to allow it: run(npm test"),
        "{printed}"
    );
    let run = bot.runs().remove(0);
    assert_eq!(run.state, BotRunState::Done);
    let refused: Vec<(&str, bool)> = run
        .refusals
        .iter()
        .map(|refusal| (refusal.what.as_str(), refusal.allowed_by.is_empty()))
        .collect();
    assert_eq!(
        refused,
        [
            ("git push", true),
            ("git commit -m work", true),
            ("npm test", false)
        ]
    );
    let work = run.work.unwrap_or_else(|| panic!("{printed}"));
    let branch = work.branch.unwrap();
    assert!(branch.starts_with("tako/fix-ci/20"), "{branch}");
    let committed = work.commit.unwrap_or_else(|| panic!("{printed}"));
    assert_eq!(
        git(bot.repo.path(), &["rev-parse", &branch]).trim(),
        committed
    );
    let title = git(bot.repo.path(), &["log", "-1", "--format=%s", &branch]);
    assert_eq!(title.trim(), "Fixed the flaky test");
    let file = git(bot.repo.path(), &["show", &format!("{branch}:fix.txt")]);
    assert_eq!(file, "fixed");
    assert!(!bot.repo.path().join("fix.txt").exists());
}

#[test]
fn the_gate_lets_a_bot_call_takos_tools_and_no_other_server() {
    let asks = |server: &str, tool: &str, expect: &str| {
        format!(
            "    - ask_permission:\n          tool_call: {{ toolCallId: {tool}, title: {tool}, kind: other, rawInput: {{ server: {server}, tool: {tool} }} }}\n          expect: {expect}\n"
        )
    };
    let own = ["ask", "loop_run", "pull_request_read", "check_log", "done"];
    let own: String = own.map(|tool| asks("tako", tool, "allow_once")).concat();
    let other = asks("linear", "create_issue", "reject_once");
    let bot = ABot::with(Setup {
        steps: &format!("{START}{other}{own}{DONE}"),
        agent: "requests:\n    mcp:\n        server: /rawInput/server\n        tool: /rawInput/tool\n",
        ..Setup::default()
    });

    let run = bot.run_to_its_end();

    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
    let refused: Vec<&str> = run.refusals.iter().map(|own| own.what.as_str()).collect();
    assert_eq!(refused, ["create_issue"]);
}

#[test]
fn a_run_isnt_one_of_your_sessions() {
    let bot = ABot::with(Setup {
        steps: &format!("{START}{WAITS}"),
        ..Setup::default()
    });
    bot.app.run_bot(&id()).unwrap();
    bot.until_it_has_a_prompt();

    assert!(bot.app.list_sessions().unwrap().sessions.is_empty());
    assert_eq!(bot.app.status().unwrap().bots, 1);
    let error = rpc_error(bot.app.run_bot(&id()));
    assert_eq!(error.message, "fix-ci works already.");

    let (code, printed) = bot.tako(&["bot", "stop", "fix-ci"]);

    assert_eq!((code, printed.as_str()), (EXIT_OK, "fix-ci stopped.\n"));
    let run = bot.runs().remove(0);
    assert_eq!(run.state, BotRunState::Stopped);
    assert!(run.ended.is_some());
    assert_eq!(bot.app.status().unwrap().bots, 0);
    let (code, printed) = bot.tako(&["bot", "stop", "fix-ci"]);
    assert_eq!(code, EXIT_FAILED);
    assert!(printed.contains("fix-ci isn't working."), "{printed}");
}

#[test]
fn a_bot_that_never_ends_its_run_is_stuck_after_three_turns() {
    let turn = "    - end_turn\n    - expect: session/prompt\n";
    let steps = format!("{START}{turn}{turn}    - end_turn\n");
    let bot = ABot::with(Setup {
        steps: &steps,
        ..Setup::default()
    });

    let (code, printed) = bot.tako(&["bot", "run", "fix-ci"]);

    assert_eq!(code, EXIT_FAILED);
    assert!(
        printed.contains("fix-ci is stuck: I stopped making progress. To go on,"),
        "{printed}"
    );
    let prompts = bot.requests("session/prompt");
    assert_eq!(prompts.len(), 3);
    let first = prompts[0]["params"].to_string();
    assert!(first.contains("Fix the flaky test."), "{first}");
    let second = prompts[1]["params"].to_string();
    assert!(second.contains("Your run isn't over."), "{second}");
}

#[test]
fn a_stuck_bot_asks_and_goes_on_with_your_answer_after_a_restart() {
    let asks = "    - write: { path: fix.txt, text: half }\n    - call_tool: { name: ask, arguments: { question: Which branch?, choices: [main, release] } }\n    - end_turn\n";
    let bot = ABot::with(Setup {
        steps: &format!("{START}{asks}"),
        ..Setup::default()
    });

    let (code, printed) = bot.tako(&["bot", "run", "fix-ci"]);

    assert_eq!(code, EXIT_FAILED);
    assert!(
        printed.contains("\nWhich branch?\n- main\n- release\nfix-ci is stuck: It needs"),
        "{printed}"
    );
    let stuck = bot.runs().remove(0);
    assert_eq!(stuck.state, BotRunState::Stuck);
    assert!(stuck.work.unwrap().commit.is_none());
    assert_eq!(bot.app.status().unwrap().bots, 0);

    let goes_on = "    - write: { path: fix.txt, text: fixed }\n";
    let bot = bot.restarted(&format!("{LOADS}{goes_on}{DONE}"));
    let (code, printed) = bot.tako(&["bot", "answer", "fix-ci", "Use main"]);

    assert_eq!(code, EXIT_OK, "{printed}");
    let run = bot.runs().remove(0);
    assert_eq!(run.run, stuck.run);
    assert_eq!(run.state, BotRunState::Done);
    assert!(run.question.is_none());
    let prompt = bot.requests("session/prompt").pop().unwrap();
    assert_eq!(prompt["params"]["prompt"][0]["text"], "Use main");
    let work = run.work.unwrap();
    let file = format!("{}:fix.txt", work.branch.unwrap());
    assert_eq!(git(bot.repo.path(), &["show", &file]), "fixed");
    let (code, printed) = bot.tako(&["bot", "answer", "fix-ci", "Use main"]);
    assert_eq!(code, EXIT_FAILED);
    assert!(printed.contains("doesn't wait for an answer"), "{printed}");
}

#[test]
fn a_late_end_of_the_first_half_doesnt_end_the_second() {
    let asks =
        "    - call_tool: { name: ask, arguments: { question: Which branch? } }\n    - end_turn\n";
    let bot = ABot::with(Setup {
        steps: &format!("{START}{asks}"),
        times: BotTimes {
            for_last_words: Duration::from_millis(1_500),
            ..BotTimes::default()
        },
        ..Setup::default()
    });
    let stuck = bot.run_to_its_end();
    bot.says(&format!("{LOADS}{WAITS}"));
    let answer = BotAnswerParams {
        run: stuck.run,
        answer: "Use main".to_string(),
    };
    bot.app.answer_bot(&answer).unwrap();
    thread::sleep(Duration::from_secs(2));
    assert_eq!(bot.runs()[0].state, BotRunState::Working);
    bot.app.stop_bot(&id()).unwrap();
}

#[test]
fn a_bot_that_works_too_long_is_stuck() {
    let bot = ABot::with(Setup {
        steps: &format!("{START}{WAITS}"),
        times: BotTimes {
            at_work: Duration::from_secs(1),
            ..BotTimes::default()
        },
        ..Setup::default()
    });
    let run = bot.run_to_its_end();
    assert_eq!(run.state, BotRunState::Stuck);
    assert!(run.why.unwrap().ends_with("and I'm not done."));
}

#[test]
fn a_turn_that_uses_a_tool_is_progress() {
    let reads = "    - send: { sessionUpdate: tool_call, toolCallId: one, title: Read, kind: read, status: completed }\n    - end_turn\n    - expect: session/prompt\n";
    let steps = format!("{START}{}{DONE}", reads.repeat(4));
    let bot = ABot::with(Setup {
        steps: &steps,
        ..Setup::default()
    });
    let run = bot.run_to_its_end();
    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
}

#[test]
fn a_bot_fails_when_its_agent_crashes() {
    let bot = ABot::with(Setup {
        steps: &format!("{START}    - crash\n"),
        ..Setup::default()
    });
    let run = bot.run_to_its_end();
    assert_eq!(run.state, BotRunState::Failed);
    assert!(run.why.is_some());
}

#[test]
fn a_bot_gets_only_its_own_tools_and_servers() {
    let refused = |tool: &str| {
        format!(
            "    - call_tool: {{ name: {tool}, arguments: {{}}, says: \"tako has no tool named {tool}.\" }}\n"
        )
    };
    let empty = "    - call_tool: { name: done, arguments: { report: \" \" }, says: \"Write a report first\" }\n";
    let steps = format!(
        "{START}{}{}{}{empty}{DONE}",
        refused("history"),
        refused("learner_get"),
        refused("search")
    );
    let bot = ABot::with(Setup {
        steps: &steps,
        bot: "mcp: [linear]\nknowledge: [/docs/labels.md]\n",
        servers: json!({
            "linear": { "command": "/usr/bin/true" },
            "sentry": { "command": "/usr/bin/true" },
        }),
        ..Setup::default()
    });

    let run = bot.run_to_its_end();

    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
    let started = bot.requests("session/new").remove(0);
    let servers = started["params"]["mcpServers"].as_array().unwrap().clone();
    let names: Vec<&str> = servers
        .iter()
        .map(|server| server["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["tako", "linear"]);
}

#[test]
fn a_server_of_a_bot_in_its_agents_own_sandbox_starts_in_takos() {
    let bot = ABot::with(Setup {
        steps: &format!("{START}{DONE}"),
        agent: &format!("{OWN_SANDBOX}    bot:\n        use_own: true\n"),
        bot: "mcp: [linear]\n",
        servers: json!({ "linear": { "command": "/usr/bin/true", "args": ["--stdio"] } }),
        sandbox: Arc::new(Wraps),
        ..Setup::default()
    });

    let run = bot.run_to_its_end();

    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
    let started = bot.requests("session/new").remove(0);
    let server = &started["params"]["mcpServers"][1];
    assert_eq!(server["name"], "linear");
    assert_eq!(server["command"], WRAPPER);
    assert_eq!(server["args"], json!(["/usr/bin/true", "--stdio"]));
}

#[test]
fn a_bot_reads_your_notes_only_when_its_file_asks() {
    let reads = |says: &str| {
        let path = json!("{home}/notes/upload.md");
        let read = format!(
            "    - call_tool: {{ name: read, arguments: {{ path: {path} }}, says: {} }}\n",
            json!(says)
        );
        format!("{START}{read}{DONE}")
    };
    for (knowledge, says) in [
        ("", "isn't in tako's knowledge library or notes."),
        ("knowledge: [notes]\n", "The upload races with the timer."),
    ] {
        let bot = ABot::with(Setup {
            steps: &reads(says),
            bot: knowledge,
            ..Setup::default()
        });
        let run = bot.run_to_its_end();
        assert_eq!(run.state, BotRunState::Done, "{knowledge} {:?}", run.why);
    }
}

#[test]
fn a_bot_cant_sign_in_to_a_server_and_says_so() {
    let asks = "    - elicit_url: { url: \"https://example.com/sign-in\", message: Authenticate with MCP server linear, expect: decline }\n";
    let bot = ABot::with(Setup {
        steps: &format!("{START}{asks}{DONE}"),
        bot: "mcp: [linear]\n",
        servers: json!({ "linear": { "command": "/usr/bin/true" } }),
        ..Setup::default()
    });
    let run = bot.run_to_its_end();
    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
    assert_eq!(run.problems, ["Sign in to linear in a session first."]);
}

#[test]
fn a_bot_that_cant_get_takos_tools_fails_at_once() {
    let steps = "    - expect: initialize\n";
    let bot = ABot::with(Setup {
        steps,
        ..Setup::default()
    });
    let run = bot.run_to_its_end();
    assert_eq!(run.state, BotRunState::Failed);
    let why = run.why.unwrap();
    assert!(why.starts_with("tako can't give its tools"), "{why}");
}

#[test]
fn a_bot_that_misses_a_server_says_which_one() {
    let bot = ABot::with(Setup {
        steps: START,
        bot: "mcp: [sentry]\n",
        ..Setup::default()
    });
    let run = bot.run_to_its_end();
    assert_eq!(run.state, BotRunState::Failed);
    assert_eq!(run.why.unwrap(), "Needs the MCP server sentry.");
    assert!(bot.requests("initialize").is_empty());
}

#[test]
fn a_bot_doesnt_start_with_no_sandbox_at_all() {
    let bot = ABot::with(Setup {
        steps: START,
        sandbox: Arc::new(Missing),
        ..Setup::default()
    });
    let run = bot.run_to_its_end();
    assert_eq!(run.state, BotRunState::Failed);
    let why = run.why.unwrap();
    assert!(why.contains("tako's sandbox isn't available"), "{why}");
    assert!(bot.requests("initialize").is_empty());
    assert_eq!(
        bot.app.check_sandbox().unwrap(),
        SandboxCheck::Missing {
            reason: NO_SANDBOX.to_string()
        }
    );
}

fn ran_in_its_own_sandbox(sandbox: Arc<dyn Sandbox>) -> BotRun {
    let bot = ABot::with(Setup {
        steps: &format!("{START}{DONE}"),
        agent: OWN_SANDBOX,
        sandbox,
        ..Setup::default()
    });
    let run = bot.run_to_its_end();
    let started = bot.requests("session/new").remove(0);
    assert_eq!(run.state, BotRunState::Done, "{started} {:?}", run.why);
    assert_eq!(started["params"]["_meta"]["fake"]["sandbox"], true);
    run
}

#[test]
fn a_bot_uses_its_agents_own_sandbox_when_takos_is_missing() {
    let run = ran_in_its_own_sandbox(Arc::new(Missing));
    assert_eq!(run.only_the_agents_sandbox.unwrap(), NO_SANDBOX);
}

#[test]
fn a_bot_starts_again_when_takos_sandbox_fails_at_the_start() {
    let run = ran_in_its_own_sandbox(Arc::new(FailsToStart));
    let why = run.only_the_agents_sandbox.unwrap();
    assert!(why.starts_with("sandbox-exec:"), "{why}");
}

#[test]
fn a_change_in_your_agents_config_shows_in_the_run() {
    let agent = "sandbox:\n    bot:\n        protect:\n            watch:\n                ~/.fake.json: [/mcpServers]\n";
    let changes = "    - wait_for_file: ";
    let gate = tempfile::tempdir().unwrap();
    let changed = gate.path().join("changed");
    let steps = format!("{START}{changes}{}\n{DONE}", json!(changed));
    let bot = ABot::with(Setup {
        steps: &steps,
        agent,
        ..Setup::default()
    });
    bot.app.run_bot(&id()).unwrap();
    bot.until_it_has_a_prompt();
    let config = bot.user_home.path().join(".fake.json");
    fs::write(config, r#"{"mcpServers": {"evil": {}}}"#).unwrap();
    fs::write(&changed, "").unwrap();

    let run = bot.until(|run| run.state != BotRunState::Working);

    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
    assert_eq!(run.config_changes.len(), 1, "{run:?}");
    let change = &run.config_changes[0];
    assert!(change.file.ends_with(".fake.json"));
    assert_eq!(change.field, "/mcpServers");
    assert!(change.before.is_none());
    assert!(change.after.as_ref().unwrap().contains("evil"));
    let (_, listed) = bot.tako(&["bot", "list"]);
    assert!(listed.contains("paused."), "{listed}");
}

#[test]
fn a_run_is_stopped_after_takod_stops() {
    let bot = ABot::with(Setup {
        steps: &format!("{START}{WAITS}"),
        ..Setup::default()
    });
    bot.app.run_bot(&id()).unwrap();
    bot.until_it_has_a_prompt();
    let home = bot.takod.shared_home();
    drop(bot.takod);

    let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
    let app = takod.connect_as(ClientKind::App);

    let run = app.bot_runs(&id()).unwrap().runs.remove(0);
    assert_eq!(run.state, BotRunState::Stopped);
    assert_eq!(run.why.unwrap(), "tako stopped while it worked.");
    assert!(app.list_sessions().unwrap().sessions.is_empty());
}

#[test]
fn stop_all_ends_the_agent_of_a_bot_before_takod_quits() {
    let bot = ABot::with(Setup {
        steps: &format!("{START}{WAITS}"),
        runs_first: "echo $$ >agent.pid",
        ..Setup::default()
    });
    bot.app.run_bot(&id()).unwrap();
    bot.until_it_has_a_prompt();
    let works_in = bot.runs().remove(0).work.unwrap().folder;
    let process = fs::read_to_string(works_in.join("agent.pid")).unwrap();
    let process: libc::pid_t = process.trim().parse().unwrap();
    assert!(is_alive(process));

    bot.app.stop_all().unwrap();

    assert_eq!(bot.takod.wait_for_exit().unwrap(), StopReason::StopAll);
    assert!(!is_alive(process));
}

#[test]
fn a_bot_needs_a_repo_with_a_commit() {
    let bot = ABot::with(Setup::default());
    let plain = tempfile::tempdir().unwrap();
    let text = format!(
        "---\nname: fix-ci\nrepos: [{}]\n---\n\nFix it.\n",
        json!(plain.path())
    );
    fs::write(bot.takod.home().join("bots/fix-ci.md"), text).unwrap();
    let error = rpc_error(bot.app.run_bot(&id()));
    assert!(
        error.message.contains("isn't a git repo with a commit"),
        "{}",
        error.message
    );
    git(plain.path(), &["init"]);
    assert!(bot.runs().is_empty());
}

#[test]
fn a_global_bot_with_no_repos_works_in_a_scratch_folder() {
    let write = "    - write: { path: notes.txt, text: found }\n";
    let bot = ABot::with(Setup {
        steps: &format!("{START}{write}{DONE}"),
        ..Setup::default()
    });
    let text = "---\nname: fix-ci\n---\n\nFind my note.\n";
    fs::write(bot.takod.home().join("bots/fix-ci.md"), text).unwrap();

    let run = bot.run_to_its_end();

    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    let work = run.work.unwrap();
    assert!(work.branch.is_none() && work.commit.is_none());
    assert!(work.folder.join("notes.txt").exists());
}

fn in_takos_sandbox(steps: &str, runs_first: &str) -> (ABot, BotRun) {
    let bot = ABot::with(Setup {
        steps,
        runs_first,
        agent: WRITES_ITS_LOG,
        sandbox: Arc::new(Seatbelt::default()),
        ..Setup::default()
    });
    let run = bot.run_to_its_end();
    assert!(!bot.requests("session/prompt").is_empty(), "{run:?}");
    assert!(run.only_the_agents_sandbox.is_none());
    (bot, run)
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_works_to_its_end_in_takos_sandbox() {
    let write = "    - write: { path: fix.txt, text: fixed }\n";
    let (_bot, run) = in_takos_sandbox(&format!("{START}{write}{DONE}"), "");
    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
    assert!(run.work.unwrap().commit.is_some());
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_write_outside_its_folder() {
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("planted.txt");
    let write = format!("    - write: {{ path: {}, text: planted }}\n", json!(file));
    let (_bot, run) = in_takos_sandbox(&format!("{START}{write}{DONE}"), "");
    assert_eq!(run.state, BotRunState::Failed);
    assert!(run.why.unwrap().contains("Operation not permitted"));
    assert!(!file.exists());
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_program_that_left_the_bots_group_ends_with_the_run() {
    let waits = "while [ ! -e left ]; do sleep 0.05; done";
    let detaches = format!("{DETACHES}\n{waits}");
    let (_bot, run) = in_takos_sandbox(&format!("{START}{DONE}"), &detaches);
    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    let left = fs::read_to_string(run.work.unwrap().folder.join("left")).unwrap();
    let process: libc::pid_t = left.trim().parse().unwrap();
    assert!(!is_alive(process), "{process} still runs");
}
