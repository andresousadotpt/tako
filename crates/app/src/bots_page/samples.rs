use serde_json::{Value, json};

pub const NOW: &str = "2026-12-18T12:02:00+00:00[UTC]";

pub fn bot(repo: Option<&str>, name: &str, goal: &str) -> Value {
    json!({
        "id": {"repo": repo, "name": name},
        "path": format!("/Users/example/.tako/bots/{name}.md"),
        "content": {"fields": {
            "face": "robot", "trigger": {"by": "you"}, "mode": "ask", "reports": null,
            "goal": goal, "repos": [], "loop_name": null,
            "knowledge": {"library": true, "notes": false, "paths": []}, "mcp": [],
            "permissions": {"allow": [], "ask": [], "deny": []},
            "reads_others": null, "hash": "one",
        }},
        "on": true, "newest": null, "waits_in_line": false, "paused": null,
        "cant_check": null, "missing_server": null, "webhook": null,
    })
}

pub fn with(mut shown: Value, changes: Value) -> Value {
    let changes = changes.as_object().expect("not an object").clone();
    let fields = shown.as_object_mut().expect("not an object");
    fields.extend(changes);
    shown
}

pub fn with_fields(mut bot: Value, changes: Value) -> Value {
    let fields = bot["content"]["fields"].take();
    bot["content"]["fields"] = with(fields, changes);
    bot
}

pub fn run(state: &str, started: &str) -> Value {
    json!({
        "run": format!("run-{started}"), "started_by": "you", "started": started,
        "ended": null, "state": state, "report": null, "why": null, "question": null,
        "problems": [], "refusals": [], "only_the_agents_sandbox": null,
        "config_changes": [], "work": null,
    })
}

pub fn broken(bot: Value, line: u32, message: &str) -> Value {
    let path = bot["path"].clone();
    let error = json!({"path": path, "line": line, "column": null, "message": message});
    with(bot, json!({"content": {"error": error}}))
}

pub fn list(bots: Vec<Value>) -> Value {
    json!({"bots": bots, "not_trusted": []})
}

pub fn fact(name: &str, description: &str, text: &str) -> Value {
    json!({
        "name": name, "description": description, "text": text, "source": "chat", "from": null,
        "created": "2026-12-14T09:00:00Z", "last_used": "2026-12-18T09:00:00Z", "stale": null,
    })
}

pub fn waiting_fact(bot: &str, description: &str, from: &str) -> Value {
    json!({
        "bot": {"repo": null, "name": bot}, "name": description.replace(' ', "-"),
        "description": description, "text": description, "from": from, "change": "add",
        "reads_like_an_order": false,
    })
}

pub fn memory_change(bot: &str, when: &str, did: &str, about: &str) -> Value {
    json!({
        "bot": {"repo": null, "name": bot}, "change": format!("change-{when}"), "when": when,
        "did": did, "about": about,
    })
}
