use tako_protocol::explain::{ExplainBack, ExplainState, LineOfCode, RiskyFile};
use tako_protocol::storage::RepoId;
use tako_protocol::task::Task;

use crate::sample_loop::sample_loop_with_every_step_done;

pub const SENTENCE: &str = "The client waits before it tries again";
pub const REASONS: [&str; 3] = [
    SENTENCE,
    "The server saves the key of each login",
    "A login has a time limit now",
];
const LOGIN: &str = "src/auth/login.ts";

pub fn sample_explain(state: ExplainState) -> Task {
    let mut task = sample_loop_with_every_step_done();
    let repo = RepoId("github.com/example/sync-service".to_string());
    let path = LOGIN.to_string();
    task.explain = Some(ExplainBack {
        question: "Why can't a login be sent twice now?".to_string(),
        about: Some(RiskyFile { repo, path }),
        reasons: Vec::new(),
        state,
        seconds: 40,
    });
    if let Some(run) = &mut task.run {
        run.took_seconds = Some(725);
    }
    task
}

pub fn sample_reasons(state: ExplainState) -> Task {
    let mut task = sample_explain(state);
    if let Some(explain) = &mut task.explain {
        explain.reasons = REASONS.map(str::to_string).to_vec();
    }
    task
}

pub fn one_gap(can_try_again: bool) -> ExplainState {
    ExplainState::OneGap {
        text: SENTENCE.to_string(),
        gap: "Waiting makes it rarer, not impossible.".to_string(),
        at: Some(LineOfCode {
            repo: RepoId("github.com/example/sync-service".to_string()),
            path: LOGIN.to_string(),
            line: 58,
        }),
        can_try_again,
    }
}
