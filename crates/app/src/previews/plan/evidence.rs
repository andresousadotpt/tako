use tako_protocol::evidence::Evidence;
use tako_protocol::guess::{AnswerWith, Guess, GuessState};
use tako_protocol::task::{GuessPart, LoopRunState, ResultPart, Task};
use tako_testkit::{sample_debug_loop, sample_evidence};

use super::*;

const MOCKUP: &str = "fix-an-error/243-evidence.png";
const SAID: &str = "I test one idea at a time.";

fn debugs(evidence: &[Evidence], change: impl FnOnce(&mut Task)) -> Scene {
    let mut task = with_repos_of_acme(sample_debug_loop(evidence.to_vec()));
    for one in &mut task.evidence {
        one.repo.0 = one.repo.0.replace("example", "acme");
    }
    change(&mut task);
    Scene {
        said: Some(SAID),
        ..Scene::of(task)
    }
}

fn waits_for_you(task: &mut Task) {
    task.run.as_mut().expect("the sample has a run").state = LoopRunState::WaitsForYou {
        text: Some("Read what the arms found, then press Continue.".to_string()),
        write_to: vec!["Writer".to_string()],
    };
}

fn asks(task: &mut Task) {
    task.guess = Some(Guess {
        question: "What do you think the cause is?".to_string(),
        answer_with: AnswerWith::Words,
        state: GuessState::Open,
        seconds: 0,
        arms_before: Vec::new(),
        found_by: Some("Tester".to_string()),
    });
}

fn half_right(task: &mut Task) {
    waits_for_you(task);
    let mut compare = sample_task("compare-open").compares.remove(0);
    compare.by.name = "Tester".to_string();
    compare.was_found = true;
    compare.question = "What do you think the cause is?".to_string();
    compare.why = "A key that never repeats turns the cache off, and nothing fails.".to_string();
    compare.follow_up = Some("Why seconds?".to_string());
    compare.practice_due = None;
    compare.pins.clear();
    let guessed = [
        ("The key is the problem", true),
        ("The locale is in it", false),
    ];
    compare.guess = guessed
        .map(|(text, right)| GuessPart {
            text: text.to_string(),
            right,
        })
        .to_vec();
    let found = [
        ("The key is the problem", false),
        ("The time zone is in it", true),
    ];
    compare.result = found
        .map(|(text, surprise)| ResultPart {
            text: text.to_string(),
            surprise,
        })
        .to_vec();
    task.compares = vec![compare];
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn evidence_screens() {
    let all = sample_evidence();
    preview_next_to("243-while-arms-test", MOCKUP, &debugs(&all[..2], |_| {}));
    preview_next_to("243-the-cause", MOCKUP, &debugs(&all, waits_for_you));
    preview_next_to("243-hidden", MOCKUP, &debugs(&all[..2], asks));
    preview_next_to("243-nothing-yet", MOCKUP, &debugs(&[], |_| {}));
    preview_next_to("243-half-right", MOCKUP, &debugs(&all, half_right));
    let not_proven = debugs(&all[..1], waits_for_you);
    preview_next_to("243-no-idea-right", MOCKUP, &not_proven);
    let smallest = Scene {
        window: (1_180., 860.),
        ..debugs(&all, waits_for_you)
    };
    preview_next_to("243-smallest-window", MOCKUP, &smallest);
}
