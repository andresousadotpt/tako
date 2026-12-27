use tako_protocol::model::{ModelSetting, ModelSource};
use tako_protocol::task::{Intent, Stakes, StakesWentUp};
use tako_testkit::{LoopMoment, sample_loop};

use super::*;

const LOOP_CHIPS: f32 = 168.;
const MOCKUP: &str = "build-your-own/234-change-what-tako-found.png";

fn by_auto(change: impl FnOnce(&mut Plan)) -> Task {
    task("plan-waiting", |plan| {
        for level in &mut plan.loop_choice.levels {
            if level.from == LoopSource::Repo {
                level.name = None;
            }
        }
        plan.arms.truncate(5);
        for arm in &mut plan.arms {
            arm.repos.truncate(1);
            arm.swaps.clear();
        }
        change(plan);
    })
}

fn typo() -> Task {
    by_auto(|plan| {
        plan.found.area = Some("README.md".to_string());
        plan.steps.clear();
        plan.by = None;
        for arm in [1, 3, 4] {
            plan.arms[arm].off = Some(ArmOff::NotNeeded);
        }
    })
}

fn another_model() -> Task {
    by_auto(|plan| {
        plan.arms[2].model = ModelSetting {
            agent: Some("claude-code".to_string()),
            name: Some("opus".to_string()),
            effort: Some("high".to_string()),
        };
        plan.arms[2].model_from = Some(ModelSource::Task);
    })
}

fn stakes_went_up() -> Task {
    let mut task = with_repos_of_acme(sample_loop(LoopMoment::Running));
    let plan = task.plan.as_mut().expect("the sample has a plan");
    plan.found.stakes = Stakes::High;
    plan.stakes_went_up = Some(StakesWentUp {
        name: "Writer".to_string(),
        path: "src/auth/login.ts".to_string(),
    });
    task
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn change_what_tako_found_screens() {
    let debug = by_auto(|plan| {
        plan.found.intent = Intent::Debug;
        plan.loop_choice.runs = "debug".to_string();
    });
    for (name, scene) in [
        (
            "234-intent",
            Scene::of(debug).with(&[Act::Click(393., LOOP_CHIPS)]),
        ),
        (
            "234-area",
            Scene::of(by_auto(|_| {})).with(&[Act::Click(510., LOOP_CHIPS)]),
        ),
        ("234-typo", Scene::of(typo())),
        (
            "234-model",
            Scene::of(by_auto(|_| {})).with(&[Act::Click(1330., 423.)]),
        ),
        ("234-undo", Scene::of(another_model())),
        ("234-stakes-went-up", Scene::of(stakes_went_up())),
    ] {
        preview_next_to(name, MOCKUP, &scene);
    }
}
