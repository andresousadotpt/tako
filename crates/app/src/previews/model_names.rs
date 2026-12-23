use gpui::Point;

use super::copy_text::render_after_drag;
use super::*;

const MODEL_BUTTON: Point<f32> = Point { x: 390., y: 851. };

fn takod_with_model_names() -> Arc<FakeTakod> {
    let takod = sample_takod();
    let mut reader = sample_arm("reader", "claude-code", false);
    reader["model"]["model"] = json!("sonnet");
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": [sample_folder("sync-service")],
            "repos": [],
            "mode": "ask",
            "model": {"agent": "claude-code", "name": "sonnet", "effort": "medium"},
            "arms": [reader],
        }),
    );
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [claude_with_model_names(), sample_agent("codex", "Codex")]}),
    );
    takod
}

pub(super) fn claude_with_model_names() -> Value {
    let mut claude = sample_agent("claude-code", "Claude Code");
    claude["models"] = json!(["opus", "sonnet"]);
    claude["model_names"] = json!({
        "opus": "Opus 5.5",
        "sonnet": "Sonnet 5.5",
        "haiku": "Haiku 5.5",
    });
    claude["grayed_out_models"] = json!([{
        "model": "haiku",
        "reason": "Claude Code doesn't list the model Haiku 5.5.",
    }]);
    claude["efforts"] = json!([{"model": "sonnet", "efforts": ["low", "medium", "high"]}]);
    claude
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn model_name_screens() {
    let folder = output_folder();
    for (mode, shown) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        let card = Screen {
            takod: takod_with_model_names,
            card: Some("reader"),
            ..Screen::session()
        };
        write_png(
            &render_workspace(mode, card),
            &folder.join(format!("model-name-card-{shown}.png")),
        );
        let picker = render_after_drag(
            takod_with_model_names(),
            Screen::session().selection,
            (MODEL_BUTTON, MODEL_BUTTON),
            mode,
        );
        write_png(
            &picker,
            &folder.join(format!("model-name-picker-{shown}.png")),
        );
    }
}
