use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tako_integration::arms::{Arms, params, rpc_error};
use tako_integration::one_agent::OneAgent;
use tako_integration::terminals::wait_until;
use tako_protocol::learner::{
    Area, HowSkipped, LearnerChanged, LearnerClearParams, LearnerClearResult, SkippedLearning,
    WhyNotChecked,
};
use tako_protocol::model::ModelSetting;
use tako_protocol::storage::RepoId;
use tako_protocol::{code, method};
use tako_testkit::sample;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const AGENT: &str = "fake";
const MODES: &str = "modes:\n    option: mode\n    read_only: { value: plan }\n    accept_edits: { value: write }\n";
const OPTIONS: &str = "configOptions: [{ id: mode, name: Mode, type: select, currentValue: write, options: [{ value: plan, name: Plan }, { value: write, name: Write }] }]";
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";
const RULES: &str = "permissions:\n    deny:\n        - read(prices.ts)\n";
const RIGHT: &str = r#"{"verdict": "right", "why": "It sends each change once."}"#;
const GAP: &str = r#"{"verdict": "close", "gap": "It also waits."}"#;
const WEB: &str = "www.example.com/acme/web";

fn helper(turns: &str) -> String {
    format!(
        "steps:\n    - expect: initialize\n    - expect: {{ method: session/new, reply: {{ {OPTIONS} }} }}\n    - expect: {{ method: session/set_config_option, params: {{ configId: mode, value: plan }} }}\n{turns}"
    )
}

fn says(answer: &str) -> String {
    format!("    - expect: session/prompt\n    - text: '{answer}'\n    - end_turn\n")
}

struct Setup {
    agent: OneAgent,
    arms: Arms,
    repo: RepoId,
}

impl Setup {
    fn new(turns: &str) -> Setup {
        let agent = OneAgent::with_profile(Path::new(FAKE_AGENT), &helper(turns), MODES);
        let settings = agent.home.path().join("settings.yaml");
        fs::write(settings, format!("model:\n    agent: {AGENT}\n{RULES}")).unwrap();
        let arms = agent.open_with_config(&[agent.repo.path()], |config| {
            config.practice_words.answer = Duration::from_secs(5);
        });
        wait_until("takod reads your default model", || {
            let settings = arms.app.get_settings().unwrap();
            let model = settings.values.get("model").cloned();
            let model = model.and_then(|model| serde_json::from_value::<ModelSetting>(model).ok());
            model.is_some_and(|model| model.agent.as_deref() == Some(AGENT))
        });
        wait_until("the repo has an ID", || {
            !arms.app.list_repos().unwrap().repos.is_empty()
        });
        let repo = arms.app.list_repos().unwrap().repos.remove(0).repo;
        let setup = Setup { agent, arms, repo };
        setup.write_file("net.ts", "send(change)\n");
        setup
    }

    fn write_file(&self, name: &str, text: &str) {
        fs::write(self.agent.repo.path().join(name), text).unwrap();
    }

    fn log(&self, repo: &str) -> PathBuf {
        let folder = self.agent.home.path().join("repos").join(repo);
        fs::create_dir_all(&folder).unwrap();
        folder.join("events.jsonl")
    }

    fn events(&self, repo: &str) -> Vec<Value> {
        let text = fs::read_to_string(self.log(repo)).unwrap();
        let lines = text.lines().map(serde_json::from_str);
        lines.collect::<Result<_, _>>().unwrap()
    }

    fn owe(&self, repo: &str, debt: &str, files: &[&str], more: &Value) {
        let mut line = json!({
            "at": "2026-12-20T10:00:00Z",
            "kind": "skipped",
            "question": "guess",
            "debt": debt,
            "how": "peeked",
            "files": files,
        });
        let fields = more.as_object().unwrap().clone();
        line.as_object_mut().unwrap().extend(fields);
        let log = self.log(repo);
        let before = fs::read_to_string(&log).unwrap_or_default();
        fs::write(log, format!("{before}{line}\n")).unwrap();
        wait_until("takod reads the skip", || {
            self.owed().iter().any(|own| own.debt == debt)
        });
    }

    fn owe_the_net(&self, debt: &str) {
        self.owe(&self.repo.0, debt, &["net.ts"], &json!({}));
    }

    fn owed(&self) -> Vec<SkippedLearning> {
        self.arms.app.learner_debt().unwrap().skipped
    }

    fn debts(&self) -> Vec<String> {
        self.owed().into_iter().map(|own| own.debt).collect()
    }

    fn explain(&self, debt: &str, text: &str, is_second: bool) -> LearnerClearResult {
        let params = LearnerClearParams {
            debt: debt.to_string(),
            text: text.to_string(),
            is_second,
            seconds: 41,
        };
        self.arms.app.learner_clear(&params).unwrap()
    }

    fn cant_explain(&self, debt: &str, text: &str) -> (i32, String) {
        let params = LearnerClearParams {
            debt: debt.to_string(),
            text: text.to_string(),
            is_second: false,
            seconds: 41,
        };
        let error = rpc_error(self.arms.app.learner_clear(&params));
        (error.code, error.message)
    }
}

fn gap() -> LearnerClearResult {
    LearnerClearResult::Gap {
        gap: Some("It also waits.".to_string()),
    }
}

#[test]
fn a_right_one_clears_the_skip_in_every_repo() {
    let setup = Setup::new(&says(RIGHT));
    let concepts = json!({ "concepts": ["Retries"] });
    setup.owe(&setup.repo.0, "one", &["net.ts"], &concepts);
    setup.owe(WEB, "one", &["app.ts"], &json!({}));
    let of_the_web = Area::Code {
        repo: RepoId(WEB.to_string()),
        path: "app.ts".to_string(),
    };
    let app = &setup.arms.app;
    let owed_on_the_web = || app.learner_area(&of_the_web).unwrap().debts;
    wait_until("takod reads the other repo", || owed_on_the_web() == 1);
    let owed = setup.owed();
    assert_eq!((owed.len(), owed[0].how), (1, Some(HowSkipped::Peeked)));

    let token = sample::github_token();
    let result = setup.explain("one", &format!("It sends the change, {token}"), false);
    let why = Some("It sends each change once.".to_string());
    assert_eq!(result, LearnerClearResult::Right { why });
    assert!(setup.owed().is_empty());
    assert_eq!(owed_on_the_web(), 0);
    let of_the_repo = [setup.repo.clone()];
    setup.arms.next_where(|sent| {
        sent.method == method::LEARNER_CHANGED
            && params::<LearnerChanged>(sent).repos == of_the_repo
    });

    let events = setup.events(&setup.repo.0);
    let [_, answered, cleared] = events.as_slice() else {
        panic!("three lines: {events:?}");
    };
    assert_eq!(answered["question"], "explain_back");
    assert_eq!(answered["outcome"], "right");
    assert_eq!(answered["concepts"], json!(["Retries"]));
    assert_eq!(
        (&cleared["kind"], &cleared["debt"]),
        (&json!("cleared"), &json!("one"))
    );
    assert_eq!(setup.events(WEB)[1]["kind"], "cleared");

    let prompts = setup.agent.prompts_sent();
    assert!(prompts[0].contains("send(change)") && !prompts[0].contains(&token));
}

#[test]
fn it_also_clears_what_you_owe_about_only_that_file() {
    let setup = Setup::new(&says(RIGHT));
    setup.owe_the_net("picked");
    setup.owe_the_net("same-file");
    setup.owe(&setup.repo.0, "more-files", &["net.ts", "b.ts"], &json!({}));
    setup.owe(&setup.repo.0, "no-file", &[], &json!({}));
    setup.explain("picked", "It sends the change", false);
    assert_eq!(setup.debts(), ["more-files", "no-file"]);
}

#[test]
fn a_gap_leaves_it_and_only_the_second_one_counts() {
    let setup = Setup::new(&says(GAP).repeat(2));
    setup.owe_the_net("one");
    assert_eq!(setup.explain("one", "It sends", false), gap());
    assert_eq!(setup.events(&setup.repo.0).len(), 1);
    assert_eq!(setup.explain("one", "It sends", true), gap());
    assert_eq!(setup.events(&setup.repo.0)[1]["outcome"], "wrong");
    assert_eq!(setup.debts(), ["one"]);
}

#[test]
fn a_second_right_one_changes_nothing() {
    let setup = Setup::new(&says(RIGHT));
    setup.owe_the_net("one");
    setup.explain("one", "It sends the change", true);
    let events = setup.events(&setup.repo.0);
    assert_eq!(events[1]["outcome"], "close");
    let (error, _) = setup.cant_explain("one", "It sends the change");
    assert_eq!(error, code::NOT_FOUND);
    assert_eq!(setup.events(&setup.repo.0), events);
}

#[test]
fn nobody_can_check_it_so_nothing_counts() {
    let setup = Setup::new(HANGS);
    setup.owe_the_net("one");
    let result = setup.explain("one", "It sends", true);
    let why = WhyNotChecked::NoAnswer;
    assert_eq!(result, LearnerClearResult::NotChecked { why });
    assert_eq!(setup.events(&setup.repo.0).len(), 1);
}

#[test]
fn a_file_that_agents_cant_read_is_never_sent() {
    let setup = Setup::new(&says(RIGHT));
    for file in ["prices.ts", ".env"] {
        setup.write_file(file, "const PRICE = 12\n");
        setup.owe(&setup.repo.0, file, &[file], &json!({}));
        let result = setup.explain(file, "It holds a price", false);
        let why = WhyNotChecked::AgentsCantReadTheFile;
        assert_eq!(result, LearnerClearResult::NotChecked { why }, "{file}");
    }
    assert!(setup.agent.prompts_sent().is_empty());
}

#[test]
fn a_skip_with_no_code_says_why() {
    let setup = Setup::new(&says(RIGHT));
    setup.owe(&setup.repo.0, "gone", &["gone.ts"], &json!({}));
    setup.owe(&setup.repo.0, "no-file", &[], &json!({}));
    setup.owe_the_net("one");
    let why = |debt: &str, text: &str| setup.cant_explain(debt, text).1;
    assert_eq!(why("gone", "It sends"), "The code is gone.");
    assert_eq!(why("no-file", "It sends"), "This question has no file.");
    assert_eq!(why("one", "  "), "Write what the code does first.");
}

#[test]
fn the_helper_gets_the_change_while_the_session_has_it() {
    let writes = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - write: { path: README.md, text: \"# api\\n\\nNow with retry.\\n\" }\n    - end_turn\n";
    let setup = Setup::new(&says(RIGHT));
    let saved = setup.agent.saved(&setup.arms);
    let made_at = saved
        .lines()
        .find_map(|line| line.strip_prefix("session_made_at: "))
        .unwrap();
    let of_the_session = json!({
        "session": setup.arms.session,
        "session_made_at": made_at.trim_matches(['"', '\'']),
        "task": "task-1",
    });
    setup.agent.write_script(writes);
    let arm = setup.arms.start(AGENT, "Add retry");
    let _: Value = setup.arms.next_of(method::ARM_TURN_ENDED, &arm);
    setup.agent.write_script(&helper(&says(RIGHT)));
    setup.owe(&setup.repo.0, "one", &["README.md"], &of_the_session);
    assert_eq!(setup.owed()[0].session, Some(setup.arms.session.clone()));
    setup.explain("one", "It says that retry is there", false);
    let prompts = setup.agent.prompts_sent();
    let sent = prompts.last().unwrap();
    assert!(sent.contains("+Now with retry."), "{sent}");
}
