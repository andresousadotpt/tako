use tako_protocol::code;
use tako_protocol::task::ArmOff;

use super::*;

const MOCKUP: &str = "build-your-own/236-turn-on.png";
const OPEN: [Act; 2] = [Act::Click(1367., 562.), Act::Point(1300., 624.)];
const FIRST_CHOICE: Act = Act::Click(1300., 624.);

fn no_answer() -> RpcError {
    RpcError::new(code::INTERNAL_ERROR, "takod didn't answer in 10 seconds")
}

fn skeptic_is(off: Option<ArmOff>) -> Scene {
    let task = task("plan-waiting", |plan| {
        plan.steps = five_steps();
        plan.arms[5].off = off;
    });
    Scene::of(task).with_terminals_and(Tab::Loop)
}

fn off_in(repos: &[&str]) -> Option<ArmOff> {
    let repos = repos.iter().copied().filter_map(repo).collect();
    Some(ArmOff::Repos(repos))
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn turn_on_screens() {
    let everywhere = || skeptic_is(Some(ArmOff::You));
    for (name, scene) in [
        ("236-one-repo", skeptic_is(off_in(&[SYNC])).with(&OPEN)),
        (
            "236-two-repos",
            skeptic_is(off_in(&[SYNC, WEB])).with(&OPEN),
        ),
        ("236-everywhere", everywhere().with(&OPEN)),
        ("236-this-session", skeptic_is(Some(ArmOff::Session))),
        ("236-on-again", skeptic_is(None)),
        (
            "236-it-didnt-work",
            everywhere()
                .refusing(method::ARM_FILE_SET_OFF, no_answer())
                .with(&[OPEN[0], FIRST_CHOICE, Act::Wait]),
        ),
    ] {
        preview_next_to(name, MOCKUP, &scene);
    }
}
