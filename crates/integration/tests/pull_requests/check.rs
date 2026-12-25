use serde_json::{Value, json};
use tako_integration::arms::script_path;
use tako_protocol::pull_request::{CheckedSummary, FindingKind};
use tako_protocol::session::{ConfirmedWorktree, SessionDeleteParams, UncommittedChangesData};

use super::*;

const MODES: &str = "modes:\n    option: mode\n    read_only: { value: plan }\n    accept_edits: { value: write }\n";
const OPEN: &str = "    - expect: initialize\n    - expect:\n          method: session/new\n          reply:\n              configOptions:\n                  - { id: mode, name: Mode, type: select, currentValue: write, options: [{ value: plan, name: Plan }, { value: write, name: Write }] }\n    - expect: session/set_config_option\n";
const READ_ONLY: &str = "    - expect: initialize\n    - expect:\n          method: session/new\n          reply:\n              configOptions:\n                  - { id: mode, name: Mode, type: select, currentValue: write, options: [{ value: plan, name: Plan }, { value: write, name: Write }] }\n    - expect:\n          method: session/set_config_option\n          params: { configId: mode, value: plan }\n    - expect: session/prompt\n";
const REASON: &str = "web first: the header needs a reader.";

fn writers() -> Setup {
    let script = format!(
        "steps:\n{OPEN}    - expect: session/prompt\n    - write: {{ path: client.rs, text: \"let key = 1;\\n\" }}\n    - end_turn\n"
    );
    let writer = FakeAgent {
        name: "writer",
        script: &script,
        extra: MODES,
    };
    let setup = Setup::with_agent(writer, SELDOM);
    setup.write_summary();
    setup
}

fn log(setup: &Setup) -> PathBuf {
    setup.arms.takod.home().join("check.jsonl")
}

fn next_agent(setup: &Setup, steps: &str) {
    let log = log(setup);
    let script = format!("log: {}\nsteps:\n{READ_ONLY}{steps}", log.display());
    fs::write(script_path(setup.arms.takod.home(), "writer"), script).unwrap();
}

fn says(answer: &Value) -> String {
    let text = serde_json::to_string(&answer.to_string()).unwrap();
    format!("    - text: {text}\n    - end_turn\n")
}

fn an_answer() -> Value {
    json!({
        "findings": [
            {"kind": "wrong", "title": "push() doesn't retry.", "detail": "See client.rs line 1.",
             "sentence": "Only push() retries.", "suggestion": "Only the client retries."},
            {"kind": "missing", "title": "The web change", "suggestion": "web reads the key."},
        ],
        "merge_order": {"repos": [2, 1], "reason": REASON},
    })
}

fn start(setup: &Setup) -> PullRequests {
    let state = setup.viewer.check_summary(setup.session()).unwrap();
    assert!(state.check.is_running && !state.check.has_failed);
    state
}

fn when_checked(setup: &Setup) -> PullRequests {
    let mut has_started = false;
    loop {
        let state = setup.next_state();
        has_started |= state.check.is_running;
        if has_started && !state.check.is_running {
            return state;
        }
    }
}

fn check(setup: &Setup, steps: &str) -> PullRequests {
    next_agent(setup, steps);
    while setup.arms.app.notifications().try_recv().is_ok() {}
    start(setup);
    when_checked(setup)
}

fn result(state: &PullRequests) -> CheckedSummary {
    assert!(!state.check.has_failed);
    state.check.result.clone().expect("the check has a result")
}

fn prompt_sent(setup: &Setup) -> String {
    let logged = fs::read_to_string(log(setup)).unwrap();
    let mut requests = logged
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap());
    let prompt = requests
        .find(|request| request["method"] == "session/prompt")
        .unwrap();
    let text = prompt.pointer("/params/prompt/0/text").unwrap();
    text.as_str().unwrap().to_string()
}

fn is_running(setup: &Setup) -> bool {
    setup.get().check.is_running
}

#[test]
fn the_findings_and_the_merge_order_reach_the_apps_and_the_pull_requests() {
    let setup = writers();
    let before = setup.get();
    assert_eq!(before.draft.order_reason, None);
    let state = check(&setup, &says(&an_answer()));
    let result = result(&state);
    assert_eq!(result.summary, SUMMARY);
    assert!(!result.files_changed);
    let kinds: Vec<FindingKind> = result.findings.iter().map(|found| found.kind).collect();
    assert_eq!(kinds, [FindingKind::Wrong, FindingKind::Missing]);
    let repos = |state: &PullRequests| -> Vec<PathBuf> {
        let repos = state.draft.repos.iter();
        repos.map(|repo| repo.worktree.clone()).collect()
    };
    let mut other_way = repos(&before);
    other_way.reverse();
    assert_eq!(repos(&state), other_way);
    assert_eq!(state.draft.order_reason.as_deref(), Some(REASON));
    let prompt = prompt_sent(&setup);
    assert!(
        prompt.contains(SUMMARY) && prompt.contains("+let key = 1;"),
        "{prompt}"
    );

    setup.open();
    let texts = text_sent(&setup.gh, "edit");
    let expected = format!("\n\n{REASON}\n\n<!-- /tako:links -->");
    assert!(
        texts.iter().any(|text| text.contains(&expected)),
        "{texts:?}"
    );
}

#[test]
fn your_own_merge_order_wins_and_has_no_reason() {
    let setup = writers();
    let worktrees = vec![setup.api.worktree.clone(), setup.web.worktree.clone()];
    setup.edit(DraftChange::Order {
        worktrees: worktrees.clone(),
    });
    let state = check(&setup, &says(&an_answer()));
    let shown = state.draft.repos.iter().map(|repo| repo.worktree.clone());
    assert!(shown.eq(worktrees));
    assert_eq!(state.draft.order_reason, None);
}

#[test]
fn a_file_that_changes_makes_the_check_old_and_your_summary_doesnt() {
    let setup = writers();
    check(&setup, &says(&an_answer()));
    let state = setup.edit(DraftChange::Summary {
        text: "Something else".to_string(),
    });
    let kept = result(&state);
    assert_eq!(
        (kept.summary.as_str(), kept.files_changed),
        (SUMMARY, false)
    );
    fs::write(setup.web.worktree.join("client.rs"), "let key = 2;\n").unwrap();
    assert!(result(&setup.get()).files_changed);
    setup.leave_out(&setup.web);
    assert!(!result(&setup.get()).files_changed);
}

#[test]
fn the_check_may_only_read() {
    let setup = writers();
    let asks = "    - ask_permission:\n          tool_call: { toolCallId: one, title: Write, kind: edit, locations: [{ path: /tmp/a.txt }] }\n          expect: reject_once\n";
    let state = check(&setup, &format!("{asks}{}", says(&json!({"findings": []}))));
    assert_eq!(result(&state).findings, []);
    let opens_its_mode = "    - send: { sessionUpdate: config_option_update, configOptions: [{ id: mode, name: Mode, type: select, currentValue: write, options: [{ value: plan, name: Plan }, { value: write, name: Write }] }] }\n";
    let state = check(&setup, &format!("{opens_its_mode}{}", says(&an_answer())));
    assert!(state.check.has_failed);
}

#[test]
fn an_answer_tako_cant_read_is_no_result_and_the_last_one_stays() {
    let setup = writers();
    let first = result(&check(&setup, &says(&an_answer())));
    for steps in [
        "    - text: It matches.\n    - end_turn\n",
        "    - error: { code: -32603, message: No }\n",
        "    - crash\n",
    ] {
        let state = check(&setup, steps);
        assert!(state.check.has_failed, "{steps}");
        assert_eq!(state.check.result, Some(first.clone()));
    }
    let state = check(&setup, &says(&json!({"findings": []})));
    assert_eq!(result(&state).findings, []);
}

#[test]
fn a_check_you_stop_isnt_a_failed_one() {
    let setup = writers();
    next_agent(&setup, "    - wait_for_cancel\n    - end_turn\n");
    start(&setup);
    let again = setup.viewer.check_summary(setup.session()).unwrap();
    assert!(again.check.is_running);
    let state = setup.viewer.stop_summary_check(setup.session()).unwrap();
    assert!(!state.check.is_running && !state.check.has_failed);
    assert_eq!(state.check.result, None);
    let state = check(&setup, &says(&an_answer()));
    assert_eq!(result(&state).findings.len(), 2);
}

#[test]
fn a_session_can_be_deleted_while_its_check_runs() {
    let setup = writers();
    next_agent(&setup, "    - wait_for_cancel\n    - end_turn\n");
    start(&setup);
    let mut params = SessionDeleteParams {
        session: setup.session().clone(),
        discard: Vec::new(),
        delete_anyway: Vec::new(),
        end_terminals: Vec::new(),
    };
    let refused = rpc_error(setup.viewer.delete_session(&params));
    let lost: UncommittedChangesData = refused.data_as().unwrap();
    let confirmed = lost.worktrees.iter().map(|lost| ConfirmedWorktree {
        worktree: lost.worktree.clone(),
        revision: lost.revision,
    });
    params.discard = confirmed.collect();
    setup.viewer.delete_session(&params).unwrap();
    assert!(!setup.api.worktree.exists() && !setup.web.worktree.exists());
}

#[test]
fn an_agent_with_no_read_only_mode_cant_check() {
    let setup = Setup::with_a_summary();
    let state = setup.get();
    assert_eq!(state.check.cant_check.as_deref(), Some("writer"));
    let error = rpc_error(setup.viewer.check_summary(setup.session()));
    assert_eq!(error.code, code::MODE_NOT_OFFERED);
    assert!(!is_running(&setup));
}

#[test]
fn an_empty_summary_and_no_repo_start_no_check() {
    let setup = writers();
    assert_eq!(setup.get().check.cant_check, None);
    let reason = || -> CantOpenReason {
        let error = rpc_error(setup.viewer.check_summary(setup.session()));
        assert_eq!(error.code, code::CANT_OPEN);
        error.data_as::<CantOpenData>().unwrap().reason
    };
    setup.edit(DraftChange::Summary {
        text: " ".to_string(),
    });
    assert_eq!(reason(), CantOpenReason::NoSummary);
    setup.write_summary();
    setup.leave_out(&setup.api);
    setup.leave_out(&setup.web);
    assert_eq!(reason(), CantOpenReason::NoRepo);
}
