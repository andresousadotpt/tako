mod due;
mod pick;
mod steps;
mod time;
mod trace;
mod your_part;

use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_testkit::{FakeTakod, LessonMoment, sample_lesson};

use super::plan::{open, takod_with};
use super::{Harness, listed_arm, session};

const ARMS: [&str; 2] = ["researcher-1", "writer-1"];
const WORKTREE: &str = "/w/.worktrees/writer-1";

fn arms() -> Vec<Value> {
    let arms = ARMS.map(|arm| {
        let mut listed = listed_arm(arm, "claude-code", false);
        listed["worktree"] = json!(WORKTREE);
        listed["repo"] = json!("github.com/example/sync-service");
        listed
    });
    arms.to_vec()
}

fn takod_at(moment: LessonMoment) -> Arc<FakeTakod> {
    takod_with(&sample_lesson(moment), arms())
}

fn lesson(moment: LessonMoment, cx: &mut TestAppContext) -> Harness {
    open(takod_at(moment), cx)
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn replies(harness: &Harness, method: &str) -> Vec<Value> {
    let sent = harness.takod.sent(method);
    sent.into_iter()
        .map(|params| params["reply"].clone())
        .collect()
}
