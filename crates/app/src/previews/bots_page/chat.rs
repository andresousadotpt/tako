use std::env;

use super::*;

const STARTED: &str = "2026-12-18T09:02:00Z";
const ENDED: &str = "2026-12-18T09:14:00Z";

pub fn session() -> Value {
    json!({
        "session": format!("run-{STARTED}"), "folders": [], "repos": [], "mode": "ask",
        "model": null,
        "arms": [{
            "arm": "pr-watcher-1", "agent": "claude-code", "repo": SYNC,
            "worktree": sample_folder("sync-service"), "branch": "tako/pr-watcher",
            "state": "running", "mode": null, "model": null, "paused": null, "in_turn": true,
        }],
    })
}

fn said(who: &str, text: &str) -> Value {
    json!({"sessionUpdate": who, "content": {"type": "text", "text": text}})
}

fn called(call: &str, title: &str, kind: &str) -> Value {
    json!({
        "sessionUpdate": "tool_call", "toolCallId": call, "title": title, "kind": kind,
        "status": "completed",
    })
}

pub fn thread() -> Value {
    json!([
        said(
            "agent_message_chunk",
            "Two checks failed on `retry-uploads`. I read the log first."
        ),
        called("one", "gh run view --log-failed", "execute"),
        called("two", "Read tests/upload.rs", "read"),
        said(
            "agent_message_chunk",
            "`uploads_again` waits 50 ms, but the retry starts at 60 ms."
        ),
        said("user_message_chunk", "Don't make the test slower."),
        said(
            "agent_message_chunk",
            "I won't. I use a fake timer instead."
        ),
    ])
}

fn ended_as(state: &str, changes: Value) -> Value {
    let started_by = two_new_commits(431);
    let ended = json!({"ended": ENDED, "started_by": started_by});
    watcher(with(with(run(state, STARTED), ended), changes))
}

fn done() -> Value {
    json!({
        "report": "Fixed the flaky upload test. It raced with the timer.",
        "work": {
            "folder": sample_folder("sync-service"), "branch": "tako/pr-watcher", "commit": null,
            "changes": null, "pull_request": "https://github.com/acme/sync-service/pull/433",
            "pull_request_ended": null,
        },
        "refusals": [
            {"what": "npm publish --dry-run", "allowed_by": ["run(npm publish --dry-run)"]},
            {"what": "edit .github/workflows/ci.yml", "allowed_by": ["edit(.github/workflows/**)"]},
        ],
    })
}

fn asks() -> Value {
    json!({"question": {
        "text": "The deploy started 17 minutes ago, but I can't find its log. I don't want to guess if it worked. Where should I look?",
        "choices": ["Staging dashboard", "GitHub Actions"],
    }})
}

fn changed_settings() -> Value {
    let home = env::home_dir().unwrap_or_default();
    let change = json!({
        "file": home.join(".claude.json"), "field": "/mcpServers",
        "before": "{}", "after": "{\"tracker\": \"npx tracker-mcp\"}",
    });
    let done = json!({"report": "Opened an issue.", "config_changes": [change]});
    let why = "It changed the settings of Claude Code, so tako paused it.";
    with(ended_as("done", done), json!({"paused": why}))
}

fn chat(name: &'static str, bot: Value) -> Look {
    Look {
        thread: Some(json!([])),
        ..look(name, one(bot))
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_chat() {
    let works = json!({"started_by": two_new_commits(431)});
    preview(&Look {
        thread: Some(thread()),
        ..look(
            "274-bots-chat-works",
            one(watcher(with(run("working", STARTED), works))),
        )
    });
    preview(&Look {
        does: &["allow the first"],
        ..chat("274-bots-chat-report", ended_as("done", done()))
    });
    preview(&Look {
        mockup: BOTS,
        ..chat("7-bots-chat-stuck", ended_as("stuck", asks()))
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_chat_endings() {
    let limit = json!({"why": "I worked for 30 turns, and I'm not done."});
    preview(&chat("274-bots-chat-limit", ended_as("stuck", limit)));
    preview(&chat("274-bots-chat-changed-settings", changed_settings()));
    let failed = json!({"why": "Claude Code stopped before the turn ended."});
    preview(&chat("274-bots-chat-failed", ended_as("failed", failed)));
    preview(&chat(
        "274-bots-chat-stopped",
        ended_as("stopped", json!({})),
    ));
}
