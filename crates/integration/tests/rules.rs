use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::json;
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, params, rpc_error, write_agents};
use tako_integration::git::{git, repo_with_readme};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{ArmStarted, ArmTurnEnded};
use tako_protocol::mode::ArmMode;
use tako_protocol::permission::{PermissionAsked, PermissionClosed};
use tako_protocol::rule::{PermissionRuleChangeParams, RuleList, RuleScope};
use tako_protocol::trust::{RepoTrustNotice, TrustState};
use tako_protocol::{code, method};
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SKIPS_REPO_CONFIG: &str = "untrusted: { meta: { fake.trustWorkspace: false } }\n";

const REQUESTS: &str = "requests:\n    command: [/rawInput/command]\n";

const CODEX_REQUESTS: &str =
    "requests:\n    mcp: { server: /rawInput/server, tool: /rawInput/tool }\n";

const MODES: &str = "modes:\n    option: mode\n    read_only: { value: plan }\n    ask: { value: default }\n    accept_edits: { value: acceptEdits }\n    auto_review: { value: auto }\n    full_access: { value: bypassPermissions }\n";

const DENY_HANDSHAKE: &str = "    - expect: initialize\n    - expect:\n          method: session/new\n          params: { _meta: { claudeCode: { options: { disallowedTools: [\"Bash(git push *)\", \"Bash(gh *)\", \"Bash(glab *)\", \"Bash(security *)\", \"Bash(curl *)\"] } } } }\n          reply:\n              configOptions:\n                  - { id: mode, name: Mode, type: select, currentValue: default, options: [{ value: bypassPermissions, name: Full }] }\n    - expect:\n          method: session/set_config_option\n          params: { configId: mode, value: bypassPermissions }\n";

const IGNORED_LINK: &str = "This link points outside the repo. tako ignores it.";

const CARGO_FMT_ALLOWED: &str = "allow:\n    - run(cargo fmt *)\n";

const CARGO_FMT_DENIED: &str = "deny:\n    - run(cargo fmt *)\n";

const NPM_TEST_ALLOWED: &str = "permissions:\n    allow:\n        - run(npm test *)\n";

struct Running {
    arms: Arms,
    repo: tempfile::TempDir,
}

impl std::ops::Deref for Running {
    type Target = Arms;

    fn deref(&self) -> &Arms {
        &self.arms
    }
}

fn start(script: &str, extra: &str, settings: &str) -> Running {
    start_with_repo_rules(script, extra, settings, None)
}

fn start_with_repo_rules(
    script: &str,
    extra: &str,
    settings: &str,
    repo_rules: Option<&str>,
) -> Running {
    let home = TempHome::new();
    fs::write(home.path().join("settings.yaml"), settings).unwrap();
    let agent = FakeAgent {
        name: "fake",
        script,
        extra: &format!("{SKIPS_REPO_CONFIG}{extra}"),
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let takod = TestTakod::start_in(home, |config| config.shipped_agents = Vec::new());
    let repo = repo_with_readme("# api\n");
    if let Some(rules) = repo_rules {
        fs::create_dir_all(repo.path().join(".tako")).unwrap();
        fs::write(repo.path().join(".tako/permissions.yaml"), rules).unwrap();
    }
    let running = Running {
        arms: Arms::open(takod, &[repo.path()]),
        repo,
    };
    running.trust_notice();
    running
}

impl Running {
    fn trust_notice(&self) -> RepoTrustNotice {
        let folder = self.repo.path().to_path_buf();
        let notification = self.arms.next_where(|notification| {
            notification.method == method::REPO_TRUST_CHANGED
                && params::<RepoTrustNotice>(notification).folder == folder
        });
        params(&notification)
    }

    fn trust_repo(&self) {
        let report = self.app.get_repo_trust(self.repo.path()).unwrap();
        self.app
            .set_repo_trust(self.repo.path(), &report.digest)
            .unwrap();
        assert_eq!(self.trust_notice().state, TrustState::Trusted);
    }

    fn trust_state(&self) -> TrustState {
        self.app.get_repo_trust(self.repo.path()).unwrap().state
    }
}

fn ask(id: &str, command: &str, expect: &str) -> String {
    format!(
        "    - ask_permission:\n          tool_call: {{ toolCallId: {id}, title: Run, kind: execute, rawInput: {{ command: {} }} }}\n          expect: {expect}\n",
        json!(command)
    )
}

fn ask_with_only_the_id(id: &str, server: &str, tool: &str, expect: &str) -> String {
    format!(
        "    - send:\n          sessionUpdate: tool_call\n          toolCallId: {id}\n          title: \"{server}: {tool}\"\n          kind: other\n          status: in_progress\n          rawInput: {{ server: {server}, tool: {tool} }}\n    - ask_permission:\n          tool_call: {{ toolCallId: {id}, kind: execute, status: pending }}\n          expect: {expect}\n"
    )
}

fn script(handshake: &str, asks: &[String]) -> String {
    format!(
        "steps:\n{handshake}    - expect: session/prompt\n{}    - end_turn\n",
        asks.concat()
    )
}

fn plain_handshake() -> String {
    "    - expect: initialize\n    - expect: session/new\n".to_string()
}

fn mode_handshake(value: &str) -> String {
    format!(
        "    - expect: initialize\n    - expect:\n          method: session/new\n          reply:\n              configOptions:\n                  - {{ id: mode, name: Mode, type: select, currentValue: default, options: [{{ value: plan, name: Plan }}, {{ value: default, name: Ask }}, {{ value: acceptEdits, name: Edits }}, {{ value: auto, name: Auto }}, {{ value: bypassPermissions, name: Full }}] }}\n    - expect:\n          method: session/set_config_option\n          params: {{ configId: mode, value: {value} }}\n"
    )
}

fn asked_tool_calls(arms: &Arms) -> Vec<String> {
    let seen = arms.until(|notification| notification.method == method::ARM_TURN_ENDED);
    seen.iter()
        .filter(|notification| notification.method == method::PERMISSION_ASKED)
        .map(|notification| {
            let asked: PermissionAsked = params(notification);
            asked.tool_call["toolCallId"].as_str().unwrap().to_string()
        })
        .collect()
}

fn turn_end(arms: &Arms) -> ArmTurnEnded {
    params(&arms.next(method::ARM_TURN_ENDED))
}

fn rule_change(
    scope: RuleScope,
    folder: Option<PathBuf>,
    rule: &str,
) -> PermissionRuleChangeParams {
    PermissionRuleChangeParams {
        scope,
        folder,
        list: RuleList::Allow,
        rule: rule.to_string(),
    }
}

#[test]
fn rules_answer_in_every_mode_where_the_agent_asks() {
    let modes = [
        (PermissionMode::Ask, "default"),
        (PermissionMode::AcceptEdits, "acceptEdits"),
        (PermissionMode::AutoReview, "auto"),
        (PermissionMode::FullAccess, "bypassPermissions"),
    ];
    for (mode, value) in modes {
        let asks = [
            ask("npm", "npm test -- --watch=false", "allow_once"),
            ask("push", "git push origin main", "reject_once"),
            ask("both", "npm test && git push", "reject_once"),
            ask("in-a-folder", "git -C . push", "reject_once"),
        ];
        let settings = format!("permission_mode: {}\n{NPM_TEST_ALLOWED}", mode_name(mode));
        let arms = start(
            &script(&mode_handshake(value), &asks),
            &format!("{REQUESTS}{MODES}"),
            &settings,
        );
        arms.start("fake", "Run the tests");
        assert!(asked_tool_calls(&arms).is_empty(), "{mode:?}");
    }
}

fn mode_name(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::ReadOnly => "read_only",
        PermissionMode::Ask => "ask",
        PermissionMode::AcceptEdits => "accept_edits",
        PermissionMode::AutoReview => "auto_review",
        PermissionMode::FullAccess => "full_access",
    }
}

#[test]
fn a_command_no_rule_covers_asks_you() {
    let asks = [
        ask("npm", "npm test", "allow_once"),
        ask("fmt", "cargo fmt", "allow_once"),
    ];
    let arms = start(
        &script(&plain_handshake(), &asks),
        REQUESTS,
        NPM_TEST_ALLOWED,
    );
    let arm = arms.start("fake", "Run the tests");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    assert_eq!(asked.tool_call["toolCallId"], "fmt");
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    assert_eq!(turn_end(&arms).stop_reason, "end_turn");
}

#[test]
fn a_request_with_only_an_id_is_read_with_the_call_before_it() {
    let asks = [
        ask_with_only_the_id("search-1", "tako", "search", "allow_once"),
        ask_with_only_the_id("issue-1", "github", "create_issue", "allow_once"),
    ];
    let arms = start(&script(&plain_handshake(), &asks), CODEX_REQUESTS, "{}\n");
    let arm = arms.start("fake", "Look it up");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    assert_eq!(asked.tool_call["toolCallId"], "issue-1");
    assert_eq!(asked.tool_call["title"], "github: create_issue");
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    assert_eq!(turn_end(&arms).stop_reason, "end_turn");
}

#[test]
fn read_only_asks_about_a_command_an_allow_rule_covers() {
    let asks = [ask("npm", "npm test", "reject_once")];
    let settings = format!("permission_mode: read_only\n{NPM_TEST_ALLOWED}");
    let arms = start(
        &script(&mode_handshake("plan"), &asks),
        &format!("{REQUESTS}{MODES}"),
        &settings,
    );
    let arm = arms.start("fake", "Plan");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    arms.app
        .answer_permission(&asked.permission, "reject-once")
        .unwrap();
    assert_eq!(turn_end(&arms).stop_reason, "end_turn");
}

#[test]
fn a_profile_with_no_requests_asks_about_every_command() {
    let asks = [ask("npm", "npm test", "allow_once")];
    let arms = start(&script(&plain_handshake(), &asks), "", NPM_TEST_ALLOWED);
    let arm = arms.start("fake", "Run the tests");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    assert_eq!(turn_end(&arms).stop_reason, "end_turn");
}

#[test]
fn always_allow_writes_a_global_rule_and_answers_the_open_prompt() {
    let asks = [
        ask("fmt", "cargo fmt", "allow_once"),
        ask("fmt-check", "cargo fmt --check", "allow_once"),
    ];
    let arms = start(&script(&plain_handshake(), &asks), REQUESTS, "# mine\n");
    let arm = arms.start("fake", "Format");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    arms.app
        .add_permission_rule(&rule_change(RuleScope::Global, None, "run(cargo fmt *)"))
        .unwrap();
    let closed: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    assert_eq!(closed.permission, asked.permission);
    assert_eq!(closed.outcome, "allow-once");
    assert_eq!(turn_end(&arms).stop_reason, "end_turn");
    let settings = fs::read_to_string(arms.takod.home().join("settings.yaml")).unwrap();
    assert!(settings.starts_with("# mine\n"), "{settings}");
    assert!(settings.contains("run(cargo fmt *)"), "{settings}");
}

#[test]
fn always_allow_writes_a_repo_rule_in_the_session_folder() {
    let asks = [
        ask("fmt", "cargo fmt", "allow_once"),
        ask("fmt-again", "cargo fmt", "allow_once"),
    ];
    let arms = start(&script(&plain_handshake(), &asks), REQUESTS, "");
    let arm = arms.start("fake", "Format");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    let folder = arms.repo.path().to_path_buf();
    arms.app
        .add_permission_rule(&rule_change(
            RuleScope::Repo,
            Some(folder.clone()),
            "run(cargo fmt *)",
        ))
        .unwrap();
    let closed: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    assert_eq!(closed.permission, asked.permission);
    assert_eq!(closed.outcome, "allow-once");
    assert_eq!(turn_end(&arms).stop_reason, "end_turn");
    let written = fs::read_to_string(folder.join(".tako/permissions.yaml")).unwrap();
    assert!(written.contains("allow:"), "{written}");
    assert!(written.contains("run(cargo fmt *)"), "{written}");
    assert_eq!(arms.trust_state(), TrustState::Trusted);
}

#[test]
fn a_prompt_suggests_one_rule_per_part_no_rule_allows() {
    let asks = [ask(
        "both",
        "npm test sync && cargo fmt --check",
        "allow_once",
    )];
    let arms = start(
        &script(&plain_handshake(), &asks),
        REQUESTS,
        NPM_TEST_ALLOWED,
    );
    let arm = arms.start("fake", "Test and format");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    assert_eq!(asked.suggested, ["run(cargo fmt *)"]);
    assert_eq!(asked.repo_folder.as_deref(), Some(arms.repo.path()));
}

#[test]
fn a_prompt_in_a_repo_you_dont_trust_has_no_repo_folder() {
    let asks = [ask("check", "cargo check", "allow_once")];
    let arms = start_with_repo_rules(
        &script(&plain_handshake(), &asks),
        REQUESTS,
        "",
        Some(CARGO_FMT_ALLOWED),
    );
    let arm = arms.start("fake", "Check");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    assert_eq!(asked.suggested, ["run(cargo check *)"]);
    assert_eq!(asked.repo_folder, None);
}

#[test]
fn repo_rules_count_only_after_you_trust_the_repo() {
    let asks = [
        ask("before", "cargo fmt", "allow_once"),
        ask("after", "cargo fmt", "allow_once"),
    ];
    let arms = start_with_repo_rules(
        &script(&plain_handshake(), &asks),
        REQUESTS,
        "",
        Some(CARGO_FMT_ALLOWED),
    );
    let arm = arms.start("fake", "Format");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    assert_eq!(asked.tool_call["toolCallId"], "before");
    arms.trust_repo();
    let closed: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    assert_eq!(closed.permission, asked.permission);
    assert_eq!(closed.outcome, "allow-once");
    assert!(asked_tool_calls(&arms).is_empty());
}

#[test]
fn a_repo_deny_rule_rejects_the_open_prompt_when_you_trust_the_repo() {
    let asks = [ask("fmt", "cargo fmt", "reject_once")];
    let arms = start_with_repo_rules(
        &script(&plain_handshake(), &asks),
        REQUESTS,
        "",
        Some(CARGO_FMT_DENIED),
    );
    let arm = arms.start("fake", "Format");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    assert_eq!(asked.tool_call["toolCallId"], "fmt");
    arms.trust_repo();
    let closed: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    assert_eq!(closed.permission, asked.permission);
    assert_eq!(closed.outcome, "reject-once");
    assert_eq!(turn_end(&arms).stop_reason, "end_turn");
}

#[test]
fn a_rule_you_write_by_hand_answers_the_open_prompt() {
    let asks = [ask("fmt", "cargo fmt", "allow_once")];
    let arms = start(&script(&plain_handshake(), &asks), REQUESTS, "");
    let arm = arms.start("fake", "Format");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    let settings = "permissions:\n    allow:\n        - run(cargo fmt *)\n";
    fs::write(arms.takod.home().join("settings.yaml"), settings).unwrap();
    let closed: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    assert_eq!(closed.permission, asked.permission);
    assert_eq!(closed.outcome, "allow-once");
    assert_eq!(turn_end(&arms).stop_reason, "end_turn");
}

#[test]
fn a_new_deny_rule_rejects_the_open_prompt() {
    let asks = [ask("fmt", "cargo fmt", "reject_once")];
    let arms = start(&script(&plain_handshake(), &asks), REQUESTS, "");
    let arm = arms.start("fake", "Format");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    let deny = PermissionRuleChangeParams {
        list: RuleList::Deny,
        ..rule_change(RuleScope::Global, None, "run(cargo fmt *)")
    };
    arms.app.add_permission_rule(&deny).unwrap();
    let closed: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    assert_eq!(closed.permission, asked.permission);
    assert_eq!(closed.outcome, "reject-once");
    assert_eq!(turn_end(&arms).stop_reason, "end_turn");
}

#[test]
fn always_allow_in_a_trusted_repo_keeps_it_trusted() {
    let asks = [ask("check", "cargo check", "allow_once")];
    let arms = start_with_repo_rules(
        &script(&plain_handshake(), &asks),
        REQUESTS,
        "",
        Some(CARGO_FMT_ALLOWED),
    );
    arms.trust_repo();
    let arm = arms.start("fake", "Check");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    arms.app
        .add_permission_rule(&rule_change(
            RuleScope::Repo,
            Some(arms.repo.path().to_path_buf()),
            "run(cargo check *)",
        ))
        .unwrap();
    let closed: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    assert_eq!(closed.permission, asked.permission);
    assert_eq!(closed.outcome, "allow-once");
    assert_eq!(turn_end(&arms).stop_reason, "end_turn");
    assert_eq!(arms.trust_state(), TrustState::Trusted);
}

#[test]
fn always_allow_in_a_repo_you_dont_trust_is_refused() {
    let arms = start_with_repo_rules(
        &script(&plain_handshake(), &[]),
        REQUESTS,
        "",
        Some(CARGO_FMT_ALLOWED),
    );
    let refused = arms.app.add_permission_rule(&rule_change(
        RuleScope::Repo,
        Some(arms.repo.path().to_path_buf()),
        "run(cargo check *)",
    ));
    assert_eq!(rpc_error(refused).code, code::NOT_TRUSTED);
    let written = fs::read_to_string(arms.repo.path().join(".tako/permissions.yaml")).unwrap();
    assert_eq!(written, CARGO_FMT_ALLOWED);
}

fn tako_ignores_repo_rules_behind_a_link(moved: &str) {
    let asks = [
        ask("npm", "npm test", "allow_once"),
        ask("fmt", "cargo fmt", "allow_once"),
    ];
    let arms = start_with_repo_rules(
        &script(&plain_handshake(), &asks),
        REQUESTS,
        NPM_TEST_ALLOWED,
        Some(CARGO_FMT_ALLOWED),
    );
    let outside = tempfile::tempdir().unwrap();
    let (link, target) = (arms.repo.path().join(moved), outside.path().join("moved"));
    fs::rename(&link, &target).unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let report = arms.app.get_repo_trust(arms.repo.path()).unwrap();
    arms.app
        .set_repo_trust(arms.repo.path(), &report.digest)
        .unwrap();
    let arm = arms.start("fake", "Format");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    assert_eq!(asked.tool_call["toolCallId"], "fmt");

    let refused = rpc_error(arms.app.add_permission_rule(&rule_change(
        RuleScope::Repo,
        Some(arms.repo.path().to_path_buf()),
        "run(cargo check *)",
    )));
    assert!(refused.message.contains(IGNORED_LINK));
    assert!(link.is_symlink());
    let rules = fs::read_to_string(arms.repo.path().join(".tako/permissions.yaml")).unwrap();
    assert_eq!(rules, CARGO_FMT_ALLOWED);
    let listed = arms.app.list_permission_rules(Some(&arms.session)).unwrap();
    assert_eq!(listed.errors[0].message, IGNORED_LINK);
}

#[test]
fn tako_ignores_a_rule_file_that_links_out_of_the_repo() {
    tako_ignores_repo_rules_behind_a_link(".tako/permissions.yaml");
}

#[test]
fn tako_ignores_a_rule_file_in_a_folder_that_links_out_of_the_repo() {
    tako_ignores_repo_rules_behind_a_link(".tako");
}

#[test]
fn deny_rules_reach_the_agent_through_the_profile_at_the_start() {
    let deny = "deny:\n    pass:\n        meta: claudeCode.options.disallowedTools\n    run: \"Bash({cmd})\"\n";
    let settings = "permission_mode: full_access\npermissions:\n    deny:\n        - run(curl *)\n        - read(.env)\n";
    let arms = start(
        &script(DENY_HANDSHAKE, &[]),
        &format!("{REQUESTS}{MODES}{deny}"),
        settings,
    );
    let arm = arms.start("fake", "Go");
    let mode: ArmMode = arms.next_of(method::ARM_MODE, &arm);
    assert_eq!(
        mode.deny_warning.as_deref(),
        Some("Deny rules for `read` don't reach fake.")
    );
    assert_eq!(turn_end(&arms).stop_reason, "end_turn");
}

#[test]
fn lists_rules_and_broken_rules_with_their_line() {
    let settings = "permissions:\n    allow:\n        - run(npm test *)\n        - exec(ls)\n    drop:\n        - run(gh *)\n";
    let arms = start(&script(&plain_handshake(), &[]), REQUESTS, settings);
    let listed = arms.app.list_permission_rules(Some(&arms.session)).unwrap();
    let rules: Vec<(RuleScope, RuleList, &str)> = listed
        .rules
        .iter()
        .map(|rule| (rule.scope, rule.list, rule.rule.as_str()))
        .collect();
    assert!(rules.contains(&(RuleScope::Global, RuleList::Allow, "run(npm test *)")));
    assert!(rules.contains(&(RuleScope::Shipped, RuleList::Deny, "run(git push *)")));
    assert!(!rules.contains(&(RuleScope::Shipped, RuleList::Deny, "run(gh *)")));
    assert_eq!(listed.errors.len(), 1);
    assert_eq!(listed.errors[0].rule, "exec(ls)");
    assert_eq!(listed.errors[0].line, Some(4));
}

#[test]
fn a_bad_rule_or_a_missing_rule_is_refused() {
    let arms = start(&script(&plain_handshake(), &[]), REQUESTS, "");
    let bad = rpc_error(arms.app.add_permission_rule(&rule_change(
        RuleScope::Global,
        None,
        "run(npm * test)",
    )));
    assert_eq!(bad.code, code::BAD_RULE);
    let missing = rpc_error(arms.app.remove_permission_rule(&rule_change(
        RuleScope::Global,
        None,
        "run(npm test *)",
    )));
    assert_eq!(missing.code, code::NOT_FOUND);
    let no_folder = rpc_error(arms.app.add_permission_rule(&rule_change(
        RuleScope::Repo,
        Some(PathBuf::from("/no/such")),
        "run(ls)",
    )));
    assert_eq!(no_folder.code, code::BAD_FOLDER);
}

#[test]
fn remove_takes_a_global_rule_out() {
    let arms = start(&script(&plain_handshake(), &[]), REQUESTS, NPM_TEST_ALLOWED);
    arms.app
        .remove_permission_rule(&rule_change(RuleScope::Global, None, "run(npm test *)"))
        .unwrap();
    let settings = fs::read_to_string(arms.takod.home().join("settings.yaml")).unwrap();
    assert!(!settings.contains("npm test"), "{settings}");
}

#[test]
fn a_push_that_skips_the_rules_fails_in_git() {
    let home = TempHome::new();
    let program = home.path().join("pushes-first");
    let script = format!(
        "#!/bin/sh\n/usr/bin/git push origin HEAD > pushed.txt 2>&1\necho \"exit $?\" >> pushed.txt\nexec '{FAKE_AGENT}' \"$@\"\n"
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, Permissions::from_mode(0o755)).unwrap();
    let agent = FakeAgent {
        name: "fake",
        script: "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - end_turn\n",
        extra: "",
    };
    write_agents(home.path(), &program, &[agent]);
    let takod = TestTakod::start_in(home, |config| config.shipped_agents = Vec::new());
    let repo = repo_with_readme("# api\n");
    let url = "https://git.example.com/acme/api.git";
    git(repo.path(), &["remote", "add", "origin", url]);
    let arms = Arms::open(takod, &[repo.path()]);
    let arm = arms.start("fake", "Hello");
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let printed = fs::read_to_string(started.folder.join("pushed.txt")).unwrap();
    assert!(printed.contains("only-takod-pushes"), "{printed}");
    assert!(printed.ends_with("exit 128\n"), "{printed}");
}
