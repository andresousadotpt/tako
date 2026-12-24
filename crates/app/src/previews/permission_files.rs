use serde_json::{Value, json};

use super::{
    AskedCommand, Prompted, SAMPLE_HOME, SAMPLE_PERMISSION, SAMPLE_SESSION, Screen, preview_screen,
    sample_asked,
};

const MOCKUP: &str = "ship-a-feature/202-permission-several-files.png";
const WRITER: &str = "writer";

type Asked = fn() -> Value;

const LONG_COMMAND: AskedCommand = AskedCommand {
    line: "set -eu\n\
        for repo in api web sync-service; do\n  \
        cd \"$HOME/work/$repo\"\n  \
        git fetch origin\n  \
        pnpm install --frozen-lockfile\n  \
        pnpm lint\n  \
        pnpm test --run\n  \
        pnpm build\n  \
        cd -\n\
        done\n\
        for name in client backoff queue; do\n  \
        node scripts/check.js \"$name\" --retries 5 --wait 200 --report \"reports/$name.json\" --folder build\n\
        done\n\
        echo one\necho two\necho three\necho four\necho five\necho six\necho seven\n\
        echo eight\necho done",
    rule: "run(git fetch *)",
};

fn in_the_worktree(path: &str) -> String {
    format!("{SAMPLE_HOME}/.tako/worktrees/sync-service/{WRITER}/{path}")
}

fn asked_for(kind: &str, paths: &[String]) -> Value {
    let locations: Vec<Value> = paths.iter().map(|path| json!({"path": path})).collect();
    let rules: Vec<String> = paths
        .iter()
        .map(|path| format!("edit({})", path.replace(&in_the_worktree(""), "")))
        .collect();
    json!({
        "permission": SAMPLE_PERMISSION,
        "session": SAMPLE_SESSION,
        "arm": WRITER,
        "tool_call": {"toolCallId": "call-3", "kind": kind, "locations": locations},
        "options": [
            {"optionId": "allow", "name": "Allow", "kind": "allow_once"},
            {"optionId": "reject", "name": "Reject", "kind": "reject_once"},
        ],
        "suggested": rules,
        "repo_folder": null,
    })
}

fn three_edits() -> Value {
    let paths = [
        "src/sync/client.ts",
        "src/sync/backoff.ts",
        "src/sync/client.test.ts",
    ];
    asked_for("edit", &paths.map(in_the_worktree))
}

fn fourteen_deletes() -> Value {
    let names = [
        "users", "teams", "keys", "batches", "retries", "events", "hooks", "plans", "seats",
        "usage", "audit", "jobs", "tokens", "flags",
    ];
    let paths: Vec<String> = (1..)
        .zip(names)
        .map(|(number, name)| in_the_worktree(&format!("migrations/{number:03}_{name}.sql")))
        .collect();
    asked_for("delete", &paths)
}

fn a_move() -> Value {
    asked_for(
        "move",
        &["src/net.ts", "src/sync/net.ts"].map(in_the_worktree),
    )
}

fn outside_the_worktree() -> Value {
    let paths = [
        in_the_worktree("src/sync/client.ts"),
        "/Users/example/.zshrc".to_string(),
    ];
    asked_for("edit", &paths)
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn permission_for_several_files_screens() {
    let states: [(&str, Asked, Prompted); 6] = [
        ("edit", three_edits, Prompted::Asking),
        ("delete", fourteen_deletes, Prompted::Asking),
        ("move", a_move, Prompted::Asking),
        ("command", || sample_asked(LONG_COMMAND), Prompted::Asking),
        ("outside", outside_the_worktree, Prompted::Asking),
        ("rules", fourteen_deletes, Prompted::AlwaysAllow),
    ];
    for (name, asked, prompted) in states {
        preview_screen(
            &format!("202-permission-{name}"),
            MOCKUP,
            Screen {
                prompted,
                asked,
                ..Screen::session()
            },
        );
    }
}
