use tako_protocol::task::LoopRunState;
use tako_testkit::{LoopMoment, sample_loop};

use super::*;

const MOCKUP: &str = "progress/264-ledger-and-pet.png";
const NARROW: f32 = 900.;

fn done(learning_seconds: u32) -> Task {
    let mut task = with_repos_of_acme(sample_loop(LoopMoment::Running));
    task.compares.clear();
    task.guess = None;
    if let Some(run) = &mut task.run {
        run.state = LoopRunState::Done;
        run.took_seconds = Some(720);
        run.flash_round_seconds = learning_seconds;
    }
    task
}

fn owes(items: u32) -> Value {
    json!({"reminder": {"items": items, "oldest": {
        "debt": "one", "question": "guess", "at": "2026-12-20T10:00:00Z", "repo": repo(SYNC),
        "files": ["src/sync/cache.ts"], "concepts": [], "session": null, "how": "peeked",
    }}})
}

fn render_look(mode: ThemeMode, items: u32, learning_seconds: u32, width: f32) -> Picture {
    let mut cx = headless_app();
    let arms = json!([sample_arm("writer-1", "claude-code", false)]);
    let takod = takod_with(&done(learning_seconds), arms);
    takod.set_reply(method::ARM_HISTORY, json!({"updates": []}));
    takod.set_reply(method::LEARNER_REMINDER, owes(items));
    takod.set_settings_file(appearance_setting(mode));
    let connector = Arc::new(FakeConnector::new(takod, true));
    let window = open_workspace_of(width, SCREEN_HEIGHT, connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Selection::Session(SessionId(PLAN_SESSION.to_string())), cx);
    });
    for _ in 0..2 {
        picture_of(window, &mut cx);
        cx.run_until_parked();
    }
    picture_of(window, &mut cx)
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn debt_reminder_screens() {
    for (name, items, learning_seconds, width) in [
        ("264-reminder", 3, 40, SCREEN_WIDTH),
        ("264-reminder-alone", 3, 0, SCREEN_WIDTH),
        ("264-reminder-narrow", 1, 40, NARROW),
    ] {
        let light = render_look(ThemeMode::Light, items, learning_seconds, width);
        let dark = render_look(ThemeMode::Dark, items, learning_seconds, width);
        write_pictures(name, MOCKUP, &light, &dark, &output_folder());
    }
}
