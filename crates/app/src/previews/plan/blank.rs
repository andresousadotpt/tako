use tako_protocol::blank::{BlankCheck, BlankState};
use tako_protocol::explain::LineOfCode;
use tako_testkit::sample_task_with_a_blank;

use super::*;

const MOCKUP: &str = "ship-a-feature/239-explain-back.png";
const ONE_LINE: &str = "ship-a-feature/271-smaller-part.png";
const SAID: &str = "push() tries again now. I left giveUp() for you.";

fn part(state: BlankState) -> Scene {
    let mut task = with_repos_of_acme(sample_task_with_a_blank(state));
    if let Some(blank) = &mut task.blank {
        blank.repo.0 = blank.repo.0.replace("example", "acme");
        blank.line = 44;
    }
    let mut writer = sample_arm("writer-1", "claude-code", false);
    writer["repo"] = json!("github.com/acme/sync-service");
    Scene {
        said: Some(SAID),
        arms: json!([writer]),
        ..Scene::of(task)
    }
}

fn checked(is_right: bool, why: &str) -> Scene {
    part(BlankState::Done {
        check: Some(BlankCheck {
            is_right,
            why: why.to_string(),
            at: Some(LineOfCode {
                repo: RepoId("github.com/acme/sync-service".to_string()),
                path: "src/sync/client.ts".to_string(),
                line: 45,
            }),
        }),
    })
}

fn one_line(state: BlankState) -> Scene {
    let mut scene = part(state);
    if let Some(blank) = &mut scene.task.blank {
        blank.only_line = Some(45);
    }
    scene
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn blank_screens() {
    let show = |name: &str, scene: &Scene| preview_next_to(name, MOCKUP, scene);
    show("239-blank", &part(BlankState::Open));
    show("239-blank-handed-back", &part(BlankState::HandedBack));
    let right = "An auth error never goes away.";
    show("239-blank-right", &checked(true, right));
    let gap = "An auth error never goes away, so trying again can't help.";
    show("239-blank-gap", &checked(false, gap));
    let smallest = Scene {
        window: (1_180., 860.),
        ..part(BlankState::Open)
    };
    show("239-blank-smallest-window", &smallest);
    let show = |name: &str, scene: &Scene| preview_next_to(name, ONE_LINE, scene);
    show("271-one-line", &one_line(BlankState::Open));
    show(
        "271-one-line-handed-back",
        &one_line(BlankState::HandedBack),
    );
}
