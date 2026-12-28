use tako_testkit::{LoopMoment, sample_loop};

use super::*;

const MOCKUP: &str = "build-your-own/235-token-use.png";
const CHIPS: f32 = 418.;

fn arm(name: &str, agent: &str, used: Option<u64>, tokens: Option<u64>) -> Value {
    let mut arm = sample_arm(name, agent, true);
    let context = used.map(|used| json!({"used": used, "size": 200_000}));
    arm["usage"] = json!({"context": context, "tokens": tokens});
    arm
}

fn scene(point_at: f32) -> Scene {
    Scene {
        arms: json!([
            arm("reader-1", "claude-code", Some(62_000), Some(48_000)),
            arm("writer-1", "codex", Some(84_210), Some(236_000)),
            arm("tester-1", "claude-code", Some(172_000), Some(410_000)),
            arm("skeptic-1", "claude-code", None, None),
        ]),
        ..Scene::of(with_repos_of_acme(sample_loop(LoopMoment::Running)))
    }
    .with(&[Act::Point(point_at, CHIPS), Act::Wait])
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn token_use_screens() {
    for (name, point_at) in [
        ("235-card", 483.),
        ("235-card-almost-full", 603.),
        ("235-card-not-reported", 709.),
    ] {
        preview_next_to(name, MOCKUP, &scene(point_at));
    }
}
