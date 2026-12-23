use super::*;

const NO_REMOTE: &str = "local/9f2c4e1";

fn takod_with_no_remote() -> Arc<FakeTakod> {
    let takod = sample_takod();
    let mut reader = sample_arm("reader", "claude-code", false);
    let mut writer = sample_arm("writer", "codex", true);
    for arm in [&mut reader, &mut writer] {
        arm["repo"] = json!(NO_REMOTE);
    }
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": [sample_folder("api")],
            "repos": [{"folder": sample_folder("api"), "repo": NO_REMOTE}],
            "mode": "ask",
            "model": null,
            "arms": [reader, writer],
        }),
    );
    takod.set_reply(
        method::REPO_LIST,
        json!({
            "repos": [{"repo": NO_REMOTE, "folders": [sample_folder("api")]}],
            "last_used": sample_last_used(),
        }),
    );
    takod
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_remote_screens() {
    let folder = output_folder();
    for (mode, shown) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        let screen = Screen {
            takod: takod_with_no_remote,
            ..Screen::session()
        };
        write_png(
            &render_workspace(mode, screen),
            &folder.join(format!("no-remote-{shown}.png")),
        );
    }
}
