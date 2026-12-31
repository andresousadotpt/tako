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
    Asks, ItemRef, PracticeAnswerParams, PracticeAnswerResult, PracticeOpenDrillParams,
    PracticeReply, PracticeStopTestParams, RightAnswer, ShownGap, Tried, Verdict,
};
use tako_protocol::storage::{RepoId, SettingsSetParams};
use takod::{CoachTimes, Config};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str =
    "name: ship\nintent: feature\nstages:\n    - stage: write\n      arms: [writer]\n";
const NET: &str = "backoff() {\n  echo $((200 * 2 ** $1))\n}\n";
const NET_HASH: &str = "0e1df0c9211b3b58";
const TEST: &str = "cd \"$(dirname \"$0\")\"\n. ./net.sh\ngot=$(backoff 1)\n[ \"$got\" = 400 ] || { echo \"expected 400, got $got\"; exit 1; }\n";
const CODE: &str = "backoff() {\n  echo ____\n}";
const DRILL_CODE: &str = "backoff() {\n  ____\n}";
const BODY: &str = "  echo $((200 * 2 ** $1))";
const ALSO_RIGHT_BODY: &str = "  local wait=$((2 ** $1))\n  echo $((200 * wait))\n";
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
        self.put_item("coding", CODE, command)
    }

    fn put_item(&self, format: &str, code: &str, command: &str) -> ItemRef {
        let Setup { commit, .. } = self;
        let folder = self.shelf().join("practice");
        fs::create_dir_all(&folder).unwrap();
        let code = json!(code);
        let text = format!(
            "---\nformat: {format}\nability: reading\ncode: {code}\ncommand: {command}\nsource: {{ code: net.sh, lines: 1-3, hash: {NET_HASH}, commit: \"{commit}\" }}\nmade: {{ at: {MADE_AT}, by: scribe, from: new, session: s, task: task-1, arm: scribe-1 }}\n---\n\nWhat waits longer each time?\n\n## Answer\n\nIt doubles.\n"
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

    fn put_drill(&self) -> ItemRef {
        let app = &self.test.arms.app;
        app.set_setting(&SettingsSetParams {
            key: vec!["no_ai_drills".to_string()],
            value: json!("on"),
            shown: Value::Null,
        })
        .unwrap();
        let item = self.put_item("drill", DRILL_CODE, COMMAND);
        self.keep_record(json!({ "format": "drill", "code": DRILL_CODE }));
        item
    }

    fn try_drill(
        &self,
        item: &ItemRef,
        reply: PracticeReply,
    ) -> Result<PracticeAnswerResult, CallError> {
        self.test.arms.app.practice_answer(&PracticeAnswerParams {
            item: item.clone(),
            reply,
            seconds: 200,
            flash_round: None,
        })
    }

    fn answer_drill(&self, item: &ItemRef, text: &str, is_late: bool) -> PracticeAnswerResult {
        let reply = drill(text, is_late, Some(COMMAND));
        let result = self.try_drill(item, reply).unwrap();
        assert_eq!(self.copies(), 0, "a copy stayed");
        result
    }

    fn reviews(&self) -> usize {
        let log = fs::read_to_string(self.shelf().join("reviews.jsonl"));
        log.map_or(0, |log| log.lines().count())
    }

    fn shown_command(&self) -> Option<String> {
        let list = self.test.arms.app.practice_list().unwrap();
        match &list.ready[0].asks {
            Asks::Gap { command } | Asks::Drill { command } => command.clone(),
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
            flash_round: None,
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

fn drill(text: &str, is_late: bool, command: Option<&str>) -> PracticeReply {
    PracticeReply::Drill {
        text: text.to_string(),
        is_late,
        shown: ShownGap {
            code: DRILL_CODE.to_string(),
            command: command.map(str::to_string),
        },
    }
}

fn shows_the_body(result: &PracticeAnswerResult) -> bool {
    let text = BODY.to_string();
    result.right == Some(RightAnswer::Body { text })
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
    assert_eq!(says.as_deref(), Some("$((200 * 2 ** $1))"));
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
    assert_eq!(setup.reviews(), 0);
}

#[test]
fn a_body_that_passes_the_test_is_right_and_a_late_one_is_close() {
    for (is_late, verdict) in [
        (false, Verdict::Right),
        (true, Verdict::Close { gap: String::new() }),
    ] {
        let setup = Setup::new(runs_tests);
        let item = setup.put_drill();
        assert_eq!(setup.shown_command().as_deref(), Some(COMMAND));
        let result = setup.answer_drill(&item, ALSO_RIGHT_BODY, is_late);
        let says = BODY.to_string();
        assert_eq!(result.tried, Some(Tried::Passed { says }));
        assert_eq!(result.verdict, verdict);
        assert!(shows_the_body(&result) && result.comes_back.is_some());
        assert_eq!(setup.reviews(), 1);
    }
}

#[test]
fn a_body_that_fails_the_test_hides_the_code_and_lets_you_try_again() {
    let setup = Setup::new(runs_tests);
    let item = setup.put_drill();
    let failed = setup.answer_drill(&item, "  echo $((100 * 2 ** $1))", false);
    assert_eq!(failed.verdict, Verdict::TryAgain);
    let output = "expected 400, got 200".to_string();
    assert_eq!(failed.tried, Some(Tried::Failed { says: None, output }));
    assert_eq!((failed.right, failed.comes_back), (None, None));
    assert_eq!(failed.answer, "");
    assert_eq!(setup.reviews(), 0);
    let passed = setup.answer_drill(&item, ALSO_RIGHT_BODY, false);
    assert_eq!(passed.verdict, Verdict::Right);
    assert_eq!(setup.reviews(), 1);
}

#[test]
fn show_the_code_ends_a_drill_as_wrong() {
    let setup = Setup::new(runs_tests);
    let item = setup.put_drill();
    let looked = setup.try_drill(&item, PracticeReply::ShowCode).unwrap();
    assert_eq!(looked.verdict, Verdict::Wrong { gap: None });
    assert!(shows_the_body(&looked) && looked.comes_back.is_some());
    assert_eq!(setup.reviews(), 1);
}

#[test]
fn a_drill_whose_test_cant_run_lets_you_rate_yourself() {
    let setup = Setup::new(has_no_sandbox);
    let item = setup.put_drill();
    let body = format!("  {}", setup.leaves_a_marker());
    let result = setup.answer_drill(&item, &body, false);
    assert_you_rate_yourself(&result);
    assert!(shows_the_body(&result) && !setup.marker().exists());
}

#[test]
fn a_drill_runs_only_the_command_of_its_own_record() {
    let setup = Setup::new(runs_tests);
    let item = setup.put_drill();
    let body = setup.leaves_a_marker();
    for shown in [None, Some("npm test")] {
        let answer = setup.try_drill(&item, drill(&body, false, shown));
        let message = rpc_error(answer).message;
        assert_eq!(message, "the item changed, so look at it again");
    }
    setup.keep_record(json!({ "code": DRILL_CODE }));
    assert_eq!(setup.shown_command(), None);
    let result = setup.try_drill(&item, drill(&body, false, None)).unwrap();
    assert_you_rate_yourself(&result);
    assert!(!setup.marker().exists());
}

#[test]
fn the_editor_of_a_drill_gets_the_file_without_the_body() {
    let mut setup = Setup::new(runs_tests);
    let file = format!("# Waits longer\n{NET}# The end\n");
    setup.commit = setup.commit_files(&[("net.sh", &file)]);
    let item = setup.put_drill();
    let params = PracticeOpenDrillParams { item };
    let app = &setup.test.arms.app;
    let only_the_function = app.practice_open_drill(&params).unwrap();
    assert_eq!(only_the_function.above, ["backoff() {"]);
    assert_eq!(only_the_function.first_line, 1);

    let own = setup.shelf().join("practice/backoff.md");
    let text = fs::read_to_string(&own).unwrap();
    fs::write(&own, text.replace("lines: 1-3", "lines: 2-4")).unwrap();
    let opened = app.practice_open_drill(&params).unwrap();
    assert_eq!(opened.above, ["# Waits longer", "backoff() {"]);
    assert_eq!(opened.below, ["}", "# The end"]);
    assert_eq!((opened.first_line, opened.indent.as_str()), (1, "  "));
    assert!(opened.comes_back_late.is_some());

    setup.put(COMMAND);
    let error = rpc_error(app.practice_open_drill(&params));
    assert_eq!(error.message, "this item is no drill");
}
