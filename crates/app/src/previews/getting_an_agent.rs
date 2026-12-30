use tako_protocol::code;

use super::*;

const PROMPT: &str = "Add retry to the sync client.";
const CLAUDE: &str = "claude-code-1";

fn takod_with(arm: Value) -> Arc<FakeTakod> {
    let takod = sample_takod();
    let mut getting = sample_agent("claude-code", "Claude Code");
    getting["state"] = json!("needs_fetch");
    let agents = [getting, sample_agent("codex", "Codex")];
    takod.set_reply(method::AGENT_LIST, json!({"agents": agents}));
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": [sample_folder("sync-service")],
            "repos": [],
            "mode": "ask",
            "model": null,
            "arms": [arm],
        }),
    );
    let updates = json!([{
        "sessionUpdate": "user_message_chunk",
        "content": {"type": "text", "text": PROMPT},
    }]);
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": updates, "lost": false}),
    );
    takod
}

fn getting_ready() -> Arc<FakeTakod> {
    let mut arm = sample_arm(CLAUDE, "claude-code", false);
    arm["waits_for_fetch"] = json!(true);
    takod_with(arm)
}

const SHORT_OUTPUT: &str = "Couldn't fetch claude-agent-acp 0.84.2. npm failed: npm error code ENOTFOUND\nnpm error network request to https://registry.npmjs.org failed";
const LONG_OUTPUT: &str = "npm error code ENOTFOUND\nnpm error syscall getaddrinfo\nnpm error errno ENOTFOUND\nnpm error network request to https://registry.npmjs.org/@anthropic-ai%2fclaude-agent-sdk failed, reason: getaddrinfo ENOTFOUND registry.npmjs.org\nnpm error network This is a problem related to network connectivity.\nnpm error network In most cases you are behind a proxy or have bad network settings.\nnpm error network\nnpm error network If you are behind a proxy, please make sure that the\nnpm error network 'proxy' config is set properly.  See: 'npm help config'\nnpm error A complete log of this run can be found in: ~/.npm/_logs/2026-12-30T09_42_00_814Z-debug-0.log";

fn failed_with_a_long_output() -> Arc<FakeTakod> {
    failed_with(LONG_OUTPUT)
}

fn failed() -> Arc<FakeTakod> {
    failed_with(SHORT_OUTPUT)
}

fn failed_with(output: &str) -> Arc<FakeTakod> {
    let mut arm = sample_arm(CLAUDE, "claude-code", false);
    arm["state"] = json!("failed");
    arm["failure"] = json!({
        "arm": CLAUDE,
        "code": code::AGENT_NOT_READY,
        "message": "npm gave no answer. Check your network.",
        "stderr": output,
        "at": "2026-12-30T09:42:00Z",
    });
    takod_with(arm)
}

fn render(mode: ThemeMode, takod: Arc<FakeTakod>, opens_details: bool) -> Picture {
    let mut cx = headless_app();
    takod.set_settings_file(appearance_setting(mode));
    let connector: Arc<dyn Connector> = Arc::new(FakeConnector::new(takod.clone(), true));
    cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
    cx.run_until_parked();
    let window = cx
        .open_window(size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT)), |window, cx| {
            let connection = shell::connection(cx);
            cx.new(|cx| Workspace::new(connection, window, cx))
        })
        .expect("can't open the headless window");
    cx.run_until_parked();
    cx.update(|cx| {
        window.update(cx, |workspace, _, cx| {
            workspace.select(Screen::session().selection, cx);
            workspace.session_view().update(cx, |view, cx| {
                view.pick(Target::Arm(ArmId(CLAUDE.to_string())), cx)
            });
        })
    })
    .expect("can't select in the window");
    cx.run_until_parked();
    let progress = json!({"agent": "claude-code", "bytes": 21_300_000, "total_bytes": 56_000_000});
    takod.notify_app(method::AGENT_FETCHING, Some(progress));
    cx.run_until_parked();
    if opens_details {
        cx.update(|cx| {
            window.update(cx, |workspace, _, cx| {
                let view = workspace.session_view();
                view.update(cx, |view, cx| view.toggle_entry(1, cx));
            })
        })
        .expect("can't open the details");
        cx.run_until_parked();
    }
    let image = cx
        .capture_screenshot(window.into())
        .expect("can't render the window");
    Picture {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    }
}

fn preview(name: &str, takod: fn() -> Arc<FakeTakod>, opens_details: bool) {
    let folder = output_folder();
    for (theme, mode) in [("light", ThemeMode::Light), ("dark", ThemeMode::Dark)] {
        let picture = render(mode, takod(), opens_details);
        write_png(&picture, &folder.join(format!("{name}-{theme}.png")));
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn getting_an_agent_screens() {
    preview("258-getting-ready", getting_ready, false);
    preview("258-failed", failed, false);
    preview("258-failed-details", failed, true);
    preview("258-failed-details-long", failed_with_a_long_output, true);
}
