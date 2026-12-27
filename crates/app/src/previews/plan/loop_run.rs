use tako_protocol::storage::FileError;
use tako_protocol::task::{LoopCantStartData, WhyNoLoop};
use tako_testkit::{LoopMoment, YOUR_SUMMARY, sample_loop, sample_loop_with_every_arm_off};

use super::*;

const MOCKUP: &str = "build-your-own/226-loop-running.png";
const NARROW: f32 = 900.;

fn arms(moment: LoopMoment) -> Value {
    let mut tester = sample_arm("tester-1", "claude-code", false);
    if moment == LoopMoment::ArmFailed {
        tester["state"] = json!("failed");
        tester["failure"] = json!({
            "arm": "tester-1", "code": 9, "message": "The agent quit.", "stderr": "exit 9",
            "at": "2026-12-27T10:00:00Z",
        });
    }
    let is_working = matches!(moment, LoopMoment::Running | LoopMoment::SentBack);
    json!([
        sample_arm("writer-1", "codex", is_working),
        tester,
        sample_arm("reviewer-1", "claude-code", false),
    ])
}

fn scene(moment: LoopMoment) -> Scene {
    Scene {
        task: with_repos_of_acme(sample_loop(moment)),
        arms: arms(moment),
        ..Scene::of(after_go(|_| {}))
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn loop_run_screens() {
    for (name, moment) in [
        ("226-running", LoopMoment::Running),
        ("226-gate", LoopMoment::AtAGate),
        ("226-sent-back", LoopMoment::SentBack),
        ("226-said-no", LoopMoment::SaidNoTooOften),
        ("226-arm-failed", LoopMoment::ArmFailed),
        ("226-arm-stopped", LoopMoment::YouStoppedAnArm),
        ("226-crashed", LoopMoment::Crashed),
        ("226-no-result", LoopMoment::NoResult),
    ] {
        preview_next_to(name, MOCKUP, &scene(moment));
    }
    for (name, moment) in [
        ("226-running-narrow", LoopMoment::Running),
        ("226-sent-back-narrow", LoopMoment::SentBack),
    ] {
        let narrow = Scene {
            window: (NARROW, SCREEN_HEIGHT),
            ..scene(moment)
        };
        preview_next_to(name, MOCKUP, &narrow);
    }
}

const IN_VIEW_MOCKUP: &str = "build-your-own/229-loop-strip-in-view.png";
const LOW: f32 = 480.;

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn strip_in_view_screens() {
    for (name, moment, width) in [
        ("229-running", LoopMoment::Running, SCREEN_WIDTH),
        ("229-gate", LoopMoment::AtAGate, SCREEN_WIDTH),
        ("229-sent-back", LoopMoment::SentBack, SCREEN_WIDTH),
        ("229-stopped", LoopMoment::SaidNoTooOften, SCREEN_WIDTH),
        ("229-narrow", LoopMoment::Running, NARROW),
    ] {
        let scrolled = Scene {
            window: (width, LOW),
            ..scene(moment)
        }
        .with(&[Act::Scroll(500., 250., -140.), Act::Wait]);
        preview_next_to(name, IN_VIEW_MOCKUP, &scrolled);
    }
}

const CHANGE: Act = Act::Click(804., 141.);

fn careful_cant_start() -> RpcError {
    let mut loop_choice = waiting(five_steps()).plan.expect("a plan").loop_choice;
    loop_choice.runs = "careful".to_string();
    let error = FileError {
        path: sample_folder(API).join(".tako/loops/careful.yaml"),
        line: Some(14),
        column: Some(16),
        message: "No arm is named reveiwer.".to_string(),
    };
    let why = WhyNoLoop::BrokenFile { error };
    RpcError::loop_cant_start("", LoopCantStartData { loop_choice, why })
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn pick_a_loop_screens() {
    let every_arm_is_off = Scene::of(with_repos_of_acme(sample_loop_with_every_arm_off()));
    preview_next_to("226-every-arm-off", MOCKUP, &every_arm_is_off);
    let menu = Scene::of(waiting(five_steps())).with(&[CHANGE]);
    preview_next_to("226-loop-menu", MOCKUP, &menu);
    let cant_start = Scene {
        prompt: Some("/careful Add retry to the sync client."),
        ..scene(LoopMoment::Running)
    }
    .refusing(method::ARM_START, careful_cant_start());
    preview_next_to("226-cant-start", MOCKUP, &cant_start);
}

const WORDS_MOCKUP: &str = "build-your-own/231-gate-your-words.png";

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn your_words_at_a_gate_screens() {
    let writing = Scene {
        words_at_the_gate: Some(YOUR_SUMMARY),
        ..scene(LoopMoment::AtAGate)
    };
    let scenes = [
        ("231-gate", scene(LoopMoment::AtAGate)),
        ("231-writing", writing),
        ("231-after", scene(LoopMoment::AfterYourWords)),
        ("231-no-arm", scene(LoopMoment::AtTheLastGate)),
    ];
    for (name, scene) in scenes {
        preview_next_to(name, WORDS_MOCKUP, &scene);
    }
}

const NO_DECISIONS_MOCKUP: &str = "build-your-own/233-no-decisions.png";
const READERS_CHIP: Act = Act::Click(348., 418.);

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_decisions_screens() {
    let moment = LoopMoment::NoDecisions;
    let arms = json!([
        sample_arm("reader-1", "claude-code", false),
        sample_arm("splitter-1", "claude-code", false),
        sample_arm("writer-1", "codex", true),
    ]);
    let chips = || Scene {
        arms: arms.clone(),
        ..scene(moment)
    };
    preview_next_to("233-chip", NO_DECISIONS_MOCKUP, &chips());
    let card = chips().with(&[READERS_CHIP, Act::Wait]);
    preview_next_to("233-card", NO_DECISIONS_MOCKUP, &card);
}
