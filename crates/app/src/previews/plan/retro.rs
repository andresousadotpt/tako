use tako_protocol::retro::Retro;
use tako_protocol::task::CompareState;

use super::*;

const MOCKUP: &str = "ship-a-feature/239-explain-back.png";

fn asks(retro: Retro) -> Scene {
    let mut task = with_repos_of_acme(sample_task("compare-open"));
    for compare in &mut task.compares {
        compare.state = CompareState::Closed;
    }
    task.retro = Some(retro);
    Scene::of(task)
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn retro_screens() {
    preview_next_to("239-retro", MOCKUP, &asks(Retro::Open));
    preview_next_to("239-retro-saved", MOCKUP, &asks(Retro::Saved));
}
