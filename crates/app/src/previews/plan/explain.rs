use tako_protocol::explain::ExplainState;
use tako_protocol::task::Task;
use tako_testkit::{SENTENCE, one_gap, sample_explain, sample_reasons};

use super::*;

const MOCKUP: &str = "ship-a-feature/239-explain-back.png";
const EASIER: &str = "ship-a-feature/244-easier-question.png";
const SAID: &str = "The server saves the key of each login, and ignores a key it knows.";

fn explains(state: ExplainState) -> Scene {
    shows(sample_explain(state))
}

fn shows(sample: Task) -> Scene {
    let mut task = with_repos_of_acme(sample);
    task.compares.clear();
    if let Some(explain) = &mut task.explain {
        let about = explain.about.iter_mut().map(|about| &mut about.repo);
        let line = match &mut explain.state {
            ExplainState::OneGap { at, .. } => at.as_mut().map(|at| &mut at.repo),
            _ => None,
        };
        for repo in about.chain(line) {
            repo.0 = repo.0.replace("example", "acme");
        }
    }
    Scene {
        said: Some(SAID),
        ..Scene::of(task)
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn explain_screens() {
    let show = |name: &str, scene: &Scene| preview_next_to(name, MOCKUP, scene);
    show("239-one-sentence", &explains(ExplainState::Open));
    let checking = ExplainState::Checking {
        text: SENTENCE.to_string(),
        is_second: false,
    };
    show("239-checking", &explains(checking));
    show("239-one-gap", &explains(one_gap(true)));
    let right = ExplainState::Right {
        why: "The key makes a second login do nothing.".to_string(),
        at: None,
    };
    show("239-right", &explains(right));
    show("239-skipped", &explains(ExplainState::Owed { text: None }));
    let smallest = Scene {
        window: (1_180., 860.),
        ..explains(one_gap(true))
    };
    show("239-smallest-window", &smallest);
    let pick = |name: &str, state| {
        preview_next_to(name, EASIER, &shows(sample_reasons(state)));
    };
    pick("244-reasons", ExplainState::Open);
    pick("244-not-that-one", one_gap(false));
}
