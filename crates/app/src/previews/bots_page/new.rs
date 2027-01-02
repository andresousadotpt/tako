use super::*;

const PAGE: &str = "delegate-to-a-bot/276-bots-new-and-settings.png";

fn form(name: &'static str, does: &'static [&'static str]) -> Look {
    Look {
        mockup: PAGE,
        does,
        ..look(name, one(waits()))
    }
}

fn from_github(webhook: Value) -> Value {
    let triage = bot(Some(SYNC), "issue-triage", "Sort each new issue.");
    let events = json!({"trigger": {"by": "webhook", "events": ["issues", "issue_comment"]}});
    let known = json!({
        "url": "http://127.0.0.1:47130/github/8f2c51aa", "secret": "bot-webhook-8f2c",
        "has_secret": true, "cant_listen": null, "reached": null,
    });
    with(
        with_fields(triage, events),
        json!({"webhook": with(known, webhook)}),
    )
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_new() {
    preview(&form("276-bots-new-your-chat", &["fill in your chat"]));
    preview(&form("276-bots-new-set-times", &["fill in set times"]));
    preview(&form("276-bots-new-your-prs", &["fill in your prs"]));
    preview(&form("276-bots-new-command", &["fill in a command"]));
    preview(&form("276-bots-new-github", &["fill in github"]));
    let taken = Look {
        list: one(yours("pr-watcher", "robot", "Watch my PRs.")),
        ..form("276-bots-new-taken-name", &["fill in a taken name"])
    };
    preview(&taken);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_webhook_steps() {
    let steps = |name, webhook| Look {
        mockup: PAGE,
        does: &["show the steps"],
        ..look(name, one(from_github(webhook)))
    };
    preview(&steps("276-bots-webhook", json!({})));
    let reached = json!({"reached": "2026-12-18T09:12:00Z"});
    preview(&steps("276-bots-webhook-reached", reached));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_empty() {
    let empty = Look {
        mockup: "onboarding/26-bots-empty.png",
        ..look(
            "26-bots-empty",
            Some(json!({"bots": [], "not_trusted": []})),
        )
    };
    preview(&empty);
    preview(&Look {
        name: "26-bots-empty-idea",
        does: &["open the inbox idea"],
        ..empty
    });
}
