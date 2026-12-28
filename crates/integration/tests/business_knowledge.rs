use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::WAIT;
use tako_integration::arms::rpc_error;
use tako_integration::loops::{Actor, LoopTest, turn};
use tako_protocol::arm::ArmTurnEnded;
use tako_protocol::business_knowledge::{KeepRuleParams, RuleInAPromptParams, RuleToKeep};
use tako_protocol::learner::LearnerKnowParams;
use tako_protocol::storage::RepoId;
use tako_protocol::{code, method};
use tako_testkit::sample;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str =
    "name: ship\nintent: feature\nstages:\n    - stage: read\n      arms: [reader]\n";
const POLL: Duration = Duration::from_millis(20);
const RULE: &str = "A write must never go out twice.";

struct Setup {
    test: LoopTest,
    repo: RepoId,
}

impl Setup {
    fn new() -> Setup {
        let reader = Actor {
            name: "reader",
            fields: "tools: [read]",
            turns: &turn("", "Done."),
        };
        let test = LoopTest::prepare(FAKE_AGENT, SHIP, &[reader]);
        let readme = test.repo.path().join("README.md");
        fs::write(readme, "Each write goes to the queue.\n").unwrap();
        let started = Instant::now();
        let repo = loop {
            let mut repos = test.arms.app.list_repos().unwrap().repos;
            if let Some(listed) = repos.pop() {
                break listed.repo;
            }
            assert!(started.elapsed() < WAIT, "the repo has no ID");
            thread::sleep(POLL);
        };
        Setup { test, repo }
    }

    fn found(&self, prompt: &str) -> Option<RuleToKeep> {
        let params = RuleInAPromptParams {
            session: self.test.arms.session.clone(),
            prompt: prompt.to_string(),
        };
        self.test.arms.app.rule_in_a_prompt(&params).unwrap().found
    }

    fn params(&self, rule: &str) -> KeepRuleParams {
        KeepRuleParams {
            session: self.test.arms.session.clone(),
            repo: self.repo.clone(),
            rule: rule.to_string(),
        }
    }

    fn file(&self) -> PathBuf {
        let repos = self.test.home.path().join("repos");
        repos.join(&self.repo.0).join("knowledge.md")
    }

    fn kept(&self) -> String {
        fs::read_to_string(self.file()).unwrap_or_default()
    }
}

#[test]
fn a_rule_in_a_prompt_is_offered_once_per_task() {
    let setup = Setup::new();
    let prompt = format!("Add retry. {RULE}");
    let found = setup.found(&prompt).unwrap();
    assert_eq!(
        (found.repo, found.rule.as_str()),
        (setup.repo.clone(), RULE)
    );
    assert_eq!(setup.found(&prompt), None);
}

#[test]
fn a_prompt_with_no_rule_offers_nothing() {
    let setup = Setup::new();
    assert_eq!(setup.found("Add retry to the queue."), None);
    assert!(setup.found(RULE).is_some());
}

#[test]
fn keep_adds_a_line_with_the_date_and_undo_takes_it_back() {
    let setup = Setup::new();
    let app = &setup.test.arms.app;
    let kept = app.keep_rule(&setup.params(RULE)).unwrap();
    assert_eq!(kept.rule, RULE);
    assert_eq!(kept.file, setup.file());
    assert!(
        setup.kept().contains(&format!("- {RULE} (2")),
        "{}",
        setup.kept()
    );
    app.take_back_rule(&setup.params(RULE)).unwrap();
    assert!(!setup.kept().contains(RULE), "{}", setup.kept());
}

#[test]
fn a_line_with_a_secret_isnt_kept() {
    let setup = Setup::new();
    let rule = format!("Staging must always use {}", sample::github_token());
    let error = rpc_error(setup.test.arms.app.keep_rule(&setup.params(&rule)));
    assert_eq!(error.code, code::HAS_A_SECRET);
    assert!(!error.message.contains(&sample::github_token()));
    assert!(!setup.file().exists());
}

#[test]
fn a_repo_that_isnt_in_the_session_keeps_nothing() {
    let setup = Setup::new();
    let params = KeepRuleParams {
        repo: RepoId("github.com/acme/other".to_string()),
        ..setup.params(RULE)
    };
    let error = rpc_error(setup.test.arms.app.keep_rule(&params));
    assert_eq!(error.code, code::NOT_FOUND);
}

#[test]
fn an_agent_with_no_system_prompt_gets_the_rules_above_its_first_prompt() {
    let setup = Setup::new();
    let arms = &setup.test.arms;
    arms.app.keep_rule(&setup.params(RULE)).unwrap();
    let arm = arms.start("reader", "Add retry.");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let prompts = setup.test.prompts("reader");
    assert!(prompts[0].contains(RULE), "{prompts:?}");
    assert!(prompts[0].contains("Add retry."), "{prompts:?}");
}

#[test]
fn reset_forgets_you_and_keeps_the_business_knowledge() {
    let setup = Setup::new();
    let app = &setup.test.arms.app;
    assert!(!app.learner_state().unwrap().knows_you);
    let know = LearnerKnowParams {
        repo: setup.repo.clone(),
        path: "README.md".to_string(),
        undo: false,
    };
    app.learner_know(&know).unwrap();
    app.keep_rule(&setup.params(RULE)).unwrap();
    assert!(app.learner_state().unwrap().knows_you);
    app.learner_reset().unwrap();
    assert!(!app.learner_state().unwrap().knows_you);
    assert!(!setup.file().with_file_name("events.jsonl").exists());
    assert!(setup.kept().contains(RULE));
}
