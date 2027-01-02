use super::*;

const PAGE: &str = "delegate-to-a-bot/276-bots-new-and-settings.png";
const TALL: (f32, f32) = (1440., 1560.);

fn servers() -> Value {
    let server = |name: &str, sign_in: Value| {
        json!({
            "name": name, "scope": "global", "file": "/Users/example/.tako/mcp.json",
            "transport": "http", "secrets": [], "sign_in": sign_in, "error": null,
            "agents": [{"agent": "claude-code", "state": "sent", "reason": null}],
        })
    };
    let asked = json!([{
        "sign_in": "1", "agent": "claude-code", "host": "mail.example.com", "state": "asked",
        "reason": null,
    }]);
    json!({
        "servers": [
            server("sentry", json!([])), server("linear", json!([])), server("gmail", asked),
        ],
        "found": [], "broken": [],
    })
}

fn set_up(changes: Value) -> Value {
    let fields = json!({
        "permissions": {
            "allow": ["run(npm test *)", "edit(src/**)"], "ask": [], "deny": ["run(git push *)"],
        },
        "knowledge": {"library": true, "notes": false, "paths": ["docs/runbooks"]},
        "mcp": ["sentry"], "reports": "notification", "reads_others": "its_trigger",
    });
    with_fields(with_fields(waits(), fields), changes)
}

fn settings(name: &'static str, bot: Value) -> Look {
    Look {
        mockup: PAGE,
        size: TALL,
        servers: servers(),
        does: &["show the settings"],
        ..look(name, one(bot))
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_settings() {
    preview(&settings("276-bots-settings", set_up(json!({}))));
    let free = json!({"mcp": [], "reads_others": null, "trigger": {"by": "you"}});
    preview(&settings("276-bots-settings-alone", set_up(free)));
    let hooked = with(
        set_up(json!({"trigger": {"by": "webhook", "events": ["issues", "issue_comment"]}})),
        json!({"webhook": {
            "url": "http://127.0.0.1:47130/github/8f2c51aa", "secret": "bot-webhook-8f2c",
            "has_secret": true, "cant_listen": null, "reached": "2026-12-18T09:12:00Z",
        }}),
    );
    preview(&settings("276-bots-settings-github", hooked));
    preview(&Look {
        size: NARROW,
        does: &["select pr-watcher", "show the settings"],
        ..settings("276-bots-settings-narrow", set_up(json!({})))
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_faces_and_delete() {
    let over = |name, mockup, does| Look {
        mockup,
        does,
        ..look(name, one(waits()))
    };
    preview(&over("7-bots-faces", BOTS, &["open the faces"]));
    preview(&over("274-bots-menu", STATES, &["open the menu"]));
    preview(&over("274-bots-delete", STATES, &["ask to delete it"]));
}
