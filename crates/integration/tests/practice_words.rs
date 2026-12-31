use std::fs;
use std::path::Path;
use std::time::Duration;

use tako_integration::arms::Arms;
use tako_integration::one_agent::OneAgent;
use tako_integration::terminals::wait_until;
use tako_protocol::model::ModelSetting;
use tako_protocol::practice::{
    ItemRef, PracticeAnswerParams, PracticeAnswerResult, PracticeReply, Verdict,
};
use tako_protocol::storage::RepoId;
use tako_testkit::sample;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const AGENT: &str = "fake";
const MODES: &str = "modes:\n    option: mode\n    read_only: { value: plan }\n    accept_edits: { value: write }\n";
const OPTIONS: &str = "configOptions: [{ id: mode, name: Mode, type: select, currentValue: write, options: [{ value: plan, name: Plan }, { value: write, name: Write }] }]";
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";
const ITEM: &str = "why-a-key";
const RULES: &str = "permissions:\n    deny:\n        - read(prices.ts)\n";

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
}

impl Setup {
    fn new(turns: &str) -> Setup {
        Setup::with_source(turns, "{ doc: https://example.com/spec, tier: 1 }", |_| ())
    }

    fn with_source(turns: &str, source: &str, change: impl FnOnce(&mut takod::Config)) -> Setup {
        let agent = OneAgent::with_profile(Path::new(FAKE_AGENT), &helper(turns), MODES);
        let folder = agent.home.path().join("practice");
        write_item(&folder, source);
        let settings = agent.home.path().join("settings.yaml");
        fs::write(settings, format!("model:\n    agent: {AGENT}\n{RULES}")).unwrap();
        let arms = agent.open_with_config(&[agent.repo.path()], change);
        wait_until("takod reads your default model", || {
            let settings = arms.app.get_settings().unwrap();
            let model = settings.values.get("model").cloned();
            let model = model.and_then(|model| serde_json::from_value::<ModelSetting>(model).ok());
            model.is_some_and(|model| model.agent.as_deref() == Some(AGENT))
        });
        Setup { agent, arms }
    }

    fn write(&self, words: &str) -> PracticeAnswerResult {
        self.write_in(None, words)
    }

    fn repo(&self) -> RepoId {
        wait_until("the repo has an ID", || {
            !self.arms.app.list_repos().unwrap().repos.is_empty()
        });
        self.arms.app.list_repos().unwrap().repos.remove(0).repo
    }

    fn write_in(&self, repo: Option<RepoId>, words: &str) -> PracticeAnswerResult {
        let params = PracticeAnswerParams {
            item: ItemRef {
                repo,
                name: ITEM.to_string(),
            },
            reply: PracticeReply::Words {
                text: words.to_string(),
            },
            seconds: 12,
            flash_round: None,
        };
        self.arms.app.practice_answer(&params).unwrap()
    }

    fn reviews(&self) -> String {
        let file = self.agent.home.path().join("practice/reviews.jsonl");
        fs::read_to_string(file).unwrap_or_default()
    }
}

fn write_item(folder: &Path, source: &str) {
    fs::create_dir_all(folder).unwrap();
    let made = "made: { at: 2026-12-01T10:00:00Z, by: scribe, from: new, session: s, task: task-1, arm: scribe-1 }";
    let item = format!(
        "---\nformat: explain\nability: understanding\nsource: {source}\n{made}\n---\n\nWhy does a retry need a key?\n\n## Answer\n\nSo the server saves it once.\n"
    );
    fs::write(folder.join(format!("{ITEM}.md")), item).unwrap();
}

fn is_yours_to_rate(result: &PracticeAnswerResult) -> bool {
    matches!(result.verdict, Verdict::RateYourself { .. })
}

#[test]
fn a_helper_with_no_session_checks_your_words() {
    let setup = Setup::new(&says(r#"{"verdict": "right", "gap": ""}"#));
    let token = sample::github_token();
    let result = setup.write(&format!("It saves once, {token}"));
    assert_eq!(result.verdict, Verdict::Right);
    assert!(result.comes_back.is_some());
    assert!(setup.reviews().contains(r#""rating":"good""#));
    let prompts = setup.agent.prompts_sent();
    let [prompt] = prompts.as_slice() else {
        panic!("one prompt: {prompts:?}");
    };
    assert!(prompt.contains("Why does a retry need a key?"));
    assert!(prompt.contains("So the server saves it once."));
    assert!(prompt.contains("It saves once, ") && !prompt.contains(&token));
}

#[test]
fn the_helper_works_in_an_empty_folder_and_not_in_your_repo() {
    let setup = Setup::new(&says(r#"{"verdict": "right"}"#));
    setup.write("It saves once");
    let requests = setup.agent.requests();
    let opened = requests
        .iter()
        .find(|request| request["method"] == "session/new")
        .unwrap();
    let folder = opened["params"]["cwd"].as_str().unwrap();
    assert!(folder.ends_with("practice-words/empty"), "{folder}");
    assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
}

#[test]
fn an_almost_right_answer_names_the_gap_and_comes_back_sooner() {
    let gap = "The server must keep the keys.";
    let setup = Setup::new(&says(&format!(r#"{{"verdict": "close", "gap": "{gap}"}}"#)));
    let result = setup.write("The client sends the same key");
    let gap = gap.to_string();
    assert_eq!(result.verdict, Verdict::Close { gap });
    assert!(setup.reviews().contains(r#""rating":"hard""#));
}

#[test]
fn an_answer_nobody_can_read_leaves_the_rating_to_you() {
    let setup = Setup::new(&says("I think it is fine."));
    let result = setup.write("It saves once");
    assert!(is_yours_to_rate(&result), "{result:?}");
    assert_eq!(setup.reviews(), "");
}

#[test]
fn a_helper_that_hangs_leaves_the_rating_to_you() {
    let source = "{ doc: https://example.com/spec, tier: 1 }";
    let setup = Setup::with_source(HANGS, source, |config| {
        config.practice_words.answer = Duration::from_millis(500);
    });
    let result = setup.write("It saves once");
    assert!(is_yours_to_rate(&result), "{result:?}");
}

#[test]
fn a_file_with_a_deny_rule_or_secrets_never_reaches_the_helper() {
    let setup = Setup::new(&says(r#"{"verdict": "right"}"#));
    let repo = setup.repo();
    let folder = setup.agent.home.path().join("repos").join(&repo.0);
    let ask_about = |file: &str| {
        fs::write(setup.agent.repo.path().join(file), "const PRICE = 12\n").unwrap();
        let source = format!("{{ code: {file}, lines: 1-1, hash: abc }}");
        write_item(&folder.join("practice"), &source);
        setup.write_in(Some(repo.clone()), "It saves once")
    };
    for file in ["prices.ts", ".env"] {
        assert!(is_yours_to_rate(&ask_about(file)), "{file}");
    }
    assert!(setup.agent.prompts_sent().is_empty());
    assert_eq!(ask_about("net.ts").verdict, Verdict::Right);
    assert_eq!(setup.agent.prompts_sent().len(), 1);
}
