use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::WAIT;
use tako_integration::arms::rpc_error;
use tako_integration::git::git;
use tako_integration::loops::{Actor, LoopTest, turn};
use tako_integration::runs_directly::RunsDirectly;
use tako_platform::sandbox::NoSandbox;
use tako_protocol::CallError;
use tako_protocol::practice::{
    Asks, ItemRef, PracticeAnswerParams, PracticeAnswerResult, PracticeReply,
    PracticeStopTestParams, ShownGap, Tried, Verdict,
};
use tako_protocol::storage::RepoId;
use takod::{CoachTimes, Config};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str =
    "name: ship\nintent: feature\nstages:\n    - stage: write\n      arms: [writer]\n";
const NET: &str = "backoff() {\n  echo $((200 * 2 ** $1))\n}\n";
const NET_HASH: &str = "0e1df0c9211b3b58";
const TEST: &str = "cd \"$(dirname \"$0\")\"\n. ./net.sh\ngot=$(backoff 1)\n[ \"$got\" = 400 ] || { echo \"expected 400, got $got\"; exit 1; }\n";
const CODE: &str = "backoff() {\n  echo ____\n}";
const COMMAND: &str = "bash test.sh";
const PATH: &str = "/usr/bin:/bin";
const MADE_AT: &str = "2026-12-01T10:00:00Z";
const ALSO_RIGHT: &str = "$((100 * 2 ** ($1 + 1)))";
const POLL: Duration = Duration::from_millis(20);
const SOON: Duration = Duration::from_secs(3);

struct Setup {
    test: LoopTest,
    repo: RepoId,
    commit: String,
    outside: tempfile::TempDir,
}

fn runs_tests(config: &mut Config) {
    config.agent_env.launch_path = PATH.into();
    config.sandbox = Arc::new(RunsDirectly);
}

fn runs_short_tests(config: &mut Config) {
    runs_tests(config);
    config.practice_test = SOON;
}

#[cfg(target_os = "macos")]
fn runs_in_takos_sandbox(config: &mut Config) {
    runs_tests(config);
    config.sandbox = tako_platform::sandbox::of_this_system();
}

fn has_no_sandbox(config: &mut Config) {
    runs_tests(config);
    config.sandbox = Arc::new(NoSandbox);
}

impl Setup {
    fn new(change: fn(&mut Config)) -> Setup {
        let done = turn("", "Done.");
        let writer = Actor {
            name: "writer",
            fields: "tools: [read]",
            turns: &done,
        };
        let folder = tako_integration::git::repo_with_readme("Start here.");
        let coach = CoachTimes::default();
        let test = LoopTest::prepare_changed(folder, coach, change, FAKE_AGENT, SHIP, &[writer]);
        let started = Instant::now();
        let repo = loop {
            let mut repos = test.arms.app.list_repos().unwrap().repos;
            if let Some(listed) = repos.pop() {
                break listed.repo;
            }
            assert!(started.elapsed() < WAIT, "the repo has no ID");
            thread::sleep(POLL);
        };
        let mut setup = Setup {
            test,
            repo,
            commit: String::new(),
            outside: tempfile::tempdir().unwrap(),
        };
        setup.commit = setup.commit_files(&[("net.sh", NET), ("test.sh", TEST)]);
        setup
    }

    fn commit_files(&self, files: &[(&str, &str)]) -> String {
        for (name, text) in files {
            fs::write(self.test.repo.path().join(name), text).unwrap();
        }
        self.commit_all()
    }

    fn commit_all(&self) -> String {
        let folder = self.test.repo.path();
        git(folder, &["add", "-A"]);
        git(folder, &["commit", "-q", "-m", "Change the net"]);
        git(folder, &["rev-parse", "HEAD"])
    }

    fn shelf(&self) -> PathBuf {
        self.test.home.path().join("repos").join(&self.repo.0)
    }

    fn put(&self, command: &str) -> ItemRef {
        let Setup { commit, .. } = self;
        let folder = self.shelf().join("practice");
        fs::create_dir_all(&folder).unwrap();
        let code = json!(CODE);
        let text = format!(
            "---\nformat: coding\nability: reading\ncode: {code}\ncommand: {command}\nsource: {{ code: net.sh, lines: 1-3, hash: {NET_HASH}, commit: \"{commit}\" }}\nmade: {{ at: {MADE_AT}, by: scribe, from: new, session: s, task: task-1, arm: scribe-1 }}\n---\n\nWhat waits longer each time?\n\n## Answer\n\nIt doubles.\n"
        );
        fs::write(folder.join("backoff.md"), text).unwrap();
        ItemRef {
            repo: Some(self.repo.clone()),
            name: "backoff".to_string(),
        }
    }

    fn keep_record(&self, changes: Value) {
        let mut record = json!({
            "item": "backoff",
            "made_at": MADE_AT,
            "command": COMMAND,
            "repo": self.repo,
            "folder": "",
            "code": CODE,
            "source": { "code": "net.sh", "lines": "1-3", "hash": NET_HASH, "commit": self.commit },
        });
        let changes = changes.as_object().unwrap().clone();
        record.as_object_mut().unwrap().extend(changes);
        fs::write(
            self.shelf().join("proven-tests.jsonl"),
            format!("{record}\n"),
        )
        .unwrap();
    }

    fn put_proven(&self) -> ItemRef {
        let item = self.put(COMMAND);
        self.keep_record(json!({}));
        item
    }

    fn shown_command(&self) -> Option<String> {
        let list = self.test.arms.app.practice_list().unwrap();
        match &list.ready[0].asks {
            Asks::Gap { command } => command.clone(),
            asks => panic!("{asks:?}"),
        }
    }

    fn try_answer(
        &self,
        item: &ItemRef,
        text: &str,
        command: Option<&str>,
    ) -> Result<PracticeAnswerResult, CallError> {
        let reply = PracticeReply::Gap {
            text: text.to_string(),
            shown: ShownGap {
                code: CODE.to_string(),
                command: command.map(str::to_string),
            },
        };
        let params = PracticeAnswerParams {
            item: item.clone(),
            reply,
            seconds: 5,
        };
        self.test.arms.app.practice_answer(&params)
    }

    fn answer(&self, item: &ItemRef, text: &str) -> PracticeAnswerResult {
        let command = self.shown_command();
        let result = self.try_answer(item, text, command.as_deref()).unwrap();
        assert_eq!(self.copies(), 0, "a copy stayed");
        result
    }

    fn copies(&self) -> usize {
        let folder = self.test.home.path().join("tries");
        fs::read_dir(folder).map_or(0, Iterator::count)
    }

    fn marker(&self) -> PathBuf {
        self.outside.path().join("ran")
    }

    fn leaves_a_marker(&self) -> String {
        format!("$(touch '{}'; echo 0)", self.marker().display())
    }

    fn assert_nothing_runs(&self, item: &ItemRef) {
        let result = self.answer(item, &self.leaves_a_marker());
        assert_you_rate_yourself(&result);
        assert!(!self.marker().exists(), "the test ran");
    }

    fn until_the_marker(&self) {
        let started = Instant::now();
        while !self.marker().exists() {
            assert!(started.elapsed() < WAIT, "the test never ran");
            thread::sleep(POLL);
        }
    }
}

fn assert_you_rate_yourself(result: &PracticeAnswerResult) {
    assert!(
        matches!(result.verdict, Verdict::RateYourself { days: Some(_) }),
        "{result:?}"
    );
    assert_eq!((&result.tried, &result.comes_back), (&None, &None));
}

fn assert_passed(result: &PracticeAnswerResult) {
    let says = "$((200 * 2 ** $1))".to_string();
    assert_eq!(result.tried, Some(Tried::Passed { says }));
    assert_eq!(result.verdict, Verdict::Right);
    assert!(result.comes_back.is_some());
}

#[test]
fn a_line_that_passes_the_test_is_right() {
    let setup = Setup::new(runs_tests);
    let item = setup.put_proven();
    assert_eq!(setup.shown_command().as_deref(), Some(COMMAND));
    assert_passed(&setup.answer(&item, ALSO_RIGHT));
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_line_that_passes_the_test_in_takos_sandbox_is_right() {
    let setup = Setup::new(runs_in_takos_sandbox);
    let item = setup.put_proven();
    assert_passed(&setup.answer(&item, ALSO_RIGHT));
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_test_in_takos_sandbox_writes_nothing_outside_its_copy() {
    let setup = Setup::new(runs_in_takos_sandbox);
    let item = setup.put_proven();
    let result = setup.answer(&item, &setup.leaves_a_marker());
    assert!(
        matches!(result.tried, Some(Tried::Failed { .. })),
        "{result:?}"
    );
    assert!(!setup.marker().exists(), "the test wrote outside its copy");
}

#[test]
fn a_line_that_fails_the_test_is_wrong_and_shows_the_output() {
    let setup = Setup::new(runs_tests);
    let item = setup.put_proven();
    let result = setup.answer(&item, "$((100 * 2 ** $1))");
    let Some(Tried::Failed { says, output }) = &result.tried else {
        panic!("{result:?}");
    };
    assert_eq!(says, "$((200 * 2 ** $1))");
    assert_eq!(output, "expected 400, got 200");
    assert_eq!(result.verdict, Verdict::Wrong { gap: None });
}

#[test]
fn the_same_line_as_the_source_is_right_and_runs_nothing() {
    let setup = Setup::new(runs_tests);
    setup.commit_files(&[(
        "test.sh",
        &format!("touch '{}'\n", setup.marker().display()),
    )]);
    let item = setup.put_proven();
    let result = setup.answer(&item, "$((200*2**$1))");
    assert_eq!((result.verdict, result.tried), (Verdict::Right, None));
    assert!(!setup.marker().exists());
}

#[test]
fn a_test_that_fails_with_the_source_too_lets_you_rate_yourself() {
    let mut setup = Setup::new(runs_tests);
    let needs_a_package = "[ -d node_modules ] || exit 1\n";
    setup.commit = setup.commit_files(&[("test.sh", needs_a_package)]);
    let item = setup.put_proven();
    assert_you_rate_yourself(&setup.answer(&item, ALSO_RIGHT));
}

#[test]
fn a_test_that_hangs_ends_with_its_children() {
    let setup = Setup::new(runs_short_tests);
    let item = setup.put_proven();
    let beats = setup.marker();
    let hangs = format!(
        "$(trap '' TERM; while true; do echo beat >> '{}'; sleep 0.1; done)",
        beats.display()
    );
    assert_you_rate_yourself(&setup.answer(&item, &hangs));
    let after = fs::read(&beats).unwrap();
    thread::sleep(Duration::from_millis(500));
    assert_eq!(fs::read(&beats).unwrap(), after, "a child still runs");
}

#[test]
fn a_test_that_never_stops_printing_ends_too() {
    let setup = Setup::new(runs_short_tests);
    let item = setup.put_proven();
    assert_you_rate_yourself(&setup.answer(&item, "0; yes >&2"));
}

#[test]
fn stop_ends_the_test_and_lets_you_rate_yourself() {
    let setup = Setup::new(runs_tests);
    let item = setup.put_proven();
    let hangs = format!("$(touch '{}'; sleep 50)", setup.marker().display());
    let started = Instant::now();
    let result = thread::scope(|scope| {
        let answer = scope.spawn(|| setup.answer(&item, &hangs));
        setup.until_the_marker();
        let busy = setup.try_answer(&item, ALSO_RIGHT, Some(COMMAND));
        assert_eq!(rpc_error(busy).message, "another test still runs");
        let stop = PracticeStopTestParams { item: item.clone() };
        setup.test.arms.app.practice_stop_test(&stop).unwrap();
        answer.join().unwrap()
    });
    assert_you_rate_yourself(&result);
    assert!(started.elapsed() < Duration::from_secs(40));
    assert_passed(&setup.answer(&item, ALSO_RIGHT));
}

#[test]
fn with_no_sandbox_nothing_runs() {
    let setup = Setup::new(has_no_sandbox);
    let item = setup.put_proven();
    setup.assert_nothing_runs(&item);
}

#[test]
fn an_item_that_differs_from_its_record_runs_nothing() {
    let setup = Setup::new(runs_tests);
    let runs_more = format!("touch {}", setup.marker().display());
    let item = setup.put(&runs_more);
    setup.keep_record(json!({}));
    assert_eq!(setup.shown_command(), None);
    setup.assert_nothing_runs(&item);

    setup.put(COMMAND);
    let other_records = [
        json!({ "made_at": "2026-12-02T10:00:00Z" }),
        json!({ "code": "backoff() {\n  printf ____\n}" }),
        json!({ "item": "another" }),
        json!({ "source": { "code": "net.sh", "lines": "1-3", "hash": NET_HASH, "commit": "a".repeat(40) } }),
        json!({ "source": { "code": "test.sh", "lines": "1-3", "hash": NET_HASH, "commit": setup.commit } }),
    ];
    for changes in other_records {
        setup.keep_record(changes.clone());
        assert_eq!(setup.shown_command(), None, "{changes}");
        setup.assert_nothing_runs(&item);
    }
}

#[test]
fn an_item_with_no_record_runs_nothing() {
    let setup = Setup::new(runs_tests);
    let item = setup.put(COMMAND);
    assert_eq!(setup.shown_command(), None);
    setup.assert_nothing_runs(&item);
}

#[test]
fn a_command_the_card_did_not_show_never_runs() {
    let setup = Setup::new(runs_tests);
    let item = setup.put_proven();
    for shown in [None, Some("npm test"), Some("bash test.sh ")] {
        let answer = setup.try_answer(&item, &setup.leaves_a_marker(), shown);
        let error = rpc_error(answer);
        assert_eq!(error.message, "the item changed, so look at it again");
    }
    assert!(!setup.marker().exists());
}

#[test]
fn an_answer_goes_only_into_the_file() {
    let setup = Setup::new(runs_tests);
    let item = setup.put_proven();
    let breaks_out = format!("0\n}}\ntouch '{}'\n{{", setup.marker().display());
    assert_you_rate_yourself(&setup.answer(&item, &breaks_out));
    assert!(!setup.marker().exists());
    let net = fs::read_to_string(setup.test.repo.path().join("net.sh")).unwrap();
    assert_eq!(net, NET);
}

#[test]
fn a_commit_or_a_folder_that_isnt_there_runs_nothing() {
    let mut setup = Setup::new(runs_tests);
    let command = format!("touch '{}'", setup.marker().display());
    let item = setup.put(&command);
    let keep = |setup: &Setup, folder: &str| {
        setup.keep_record(json!({ "command": command, "folder": folder }));
    };
    for folder in ["packages/api", "..", "../..", "/etc", "/"] {
        keep(&setup, folder);
        assert_eq!(setup.shown_command().as_ref(), Some(&command), "{folder}");
        setup.assert_nothing_runs(&item);
    }
    let real_commit = std::mem::replace(&mut setup.commit, "b".repeat(40));
    setup.put(&command);
    keep(&setup, "");
    assert_eq!(setup.shown_command().as_ref(), Some(&command));
    setup.assert_nothing_runs(&item);
    setup.commit = real_commit;
    setup.put(&command);
    keep(&setup, "");
    assert_passed(&setup.answer(&item, ALSO_RIGHT));
    assert!(setup.marker().exists(), "the command never works");
}

#[test]
fn a_link_in_the_place_of_the_file_runs_nothing() {
    let mut setup = Setup::new(runs_tests);
    let outside = setup.outside.path().join("net.sh");
    fs::write(&outside, NET).unwrap();
    let own = setup.test.repo.path().join("net.sh");
    fs::remove_file(&own).unwrap();
    symlink(&outside, &own).unwrap();
    setup.commit = setup.commit_all();
    let item = setup.put_proven();
    setup.assert_nothing_runs(&item);
    assert_eq!(fs::read_to_string(&outside).unwrap(), NET);
}

#[test]
fn a_repo_whose_agent_config_you_dont_trust_runs_nothing() {
    let setup = Setup::new(runs_tests);
    let item = setup.put_proven();
    let folder = setup.test.repo.path();
    let config = folder.join(".agents/mcp.json");
    let server =
        |command: &str| json!({ "mcpServers": { "example": { "command": command } } }).to_string();
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, server("one")).unwrap();
    setup.assert_nothing_runs(&item);

    let app = &setup.test.arms.app;
    let trust = app.get_repo_trust(folder).unwrap();
    app.set_repo_trust(folder, &trust.digest).unwrap();
    fs::write(&config, server("two")).unwrap();
    setup.assert_nothing_runs(&item);

    fs::write(&config, server("one")).unwrap();
    assert_passed(&setup.answer(&item, ALSO_RIGHT));
}

#[test]
fn the_test_gets_only_the_committed_files_and_none_of_your_environment() {
    let mut setup = Setup::new(runs_tests);
    let checks = "[ ! -e .env ] && [ ! -e .git ] && [ -z \"$(ls -A \"$HOME\")\" ] && [ -z \"$TAKO_HOME$USER$SSH_AUTH_SOCK\" ] || exit 1\n";
    setup.commit = setup.commit_files(&[
        (".gitignore", ".env\n"),
        ("test.sh", &format!("{checks}{TEST}")),
    ]);
    fs::write(setup.test.repo.path().join(".env"), "TOKEN=example").unwrap();
    fs::write(setup.test.repo.path().join("test.sh"), "exit 1\n").unwrap();
    let item = setup.put_proven();
    assert_passed(&setup.answer(&item, ALSO_RIGHT));
}

#[test]
fn a_restart_clears_the_copy_that_a_crash_left() {
    let setup = Setup::new(runs_tests);
    let left = setup.test.home.path().join("tries/left/copy");
    fs::create_dir_all(&left).unwrap();
    fs::write(left.join("net.sh"), NET).unwrap();
    let Setup { test, .. } = setup;
    let test = test.restart_takod("writer", "");
    let started = Instant::now();
    while left.exists() {
        assert!(started.elapsed() < WAIT, "the copy stays");
        thread::sleep(POLL);
    }
    drop(test);
}

#[test]
fn what_you_rate_yourself_is_no_answer_yet() {
    let setup = Setup::new(has_no_sandbox);
    let item = setup.put_proven();
    setup.assert_nothing_runs(&item);
    assert!(!setup.shelf().join("practice/reviews.jsonl").exists());
}
