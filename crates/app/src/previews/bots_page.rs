mod chat;
mod edit;
mod memory;
mod new;
mod runs;
mod settings;

use super::*;
use crate::bots_page::samples::{NOW, bot, broken, run, with, with_fields};
use crate::pages::Page;

const BOTS: &str = "delegate-to-a-bot/7-bots.png";
const STATES: &str = "delegate-to-a-bot/274-bots-list-and-chat.png";
const SYNC: &str = "github.com/acme/sync-service";
const NARROW: (f32, f32) = (760., 780.);
const WATCH: &str = "Watch my open PRs until each one is merged. If CI fails, find out why.";

struct Look {
    name: &'static str,
    mockup: &'static str,
    size: (f32, f32),
    list: Option<Value>,
    thread: Option<Value>,
    runs: Vec<Value>,
    memory: Value,
    sandbox: Value,
    servers: Value,
    changed: Option<fn(&FakeTakod)>,
    does: &'static [&'static str],
}

fn pull_requests() -> Value {
    json!({"face": "robot", "trigger": {"by": "your_pull_requests", "every_ms": 60000}})
}

fn two_new_commits(number: u64) -> Value {
    json!({"pull_requests": {"changes": [{
        "url": format!("https://github.com/acme/sync-service/pull/{number}"),
        "title": "Retry uploads", "number": number, "head": null,
        "what": ["It has new commits. The newest is 9f2c4e1."],
    }]}})
}

fn watcher(newest: Value) -> Value {
    let watcher = bot(Some(SYNC), "pr-watcher", WATCH);
    with(
        with_fields(watcher, pull_requests()),
        json!({"newest": newest}),
    )
}

fn ended(started: &str, ended: &str, report: &str) -> Value {
    with(
        run("done", started),
        json!({"ended": ended, "report": report, "started_by": two_new_commits(431)}),
    )
}

fn waits() -> Value {
    watcher(ended(
        "2026-12-18T09:02:00Z",
        "2026-12-18T09:14:00Z",
        "Fixed the flaky upload test.",
    ))
}

fn works() -> Value {
    watcher(with(
        run("working", "2026-12-18T11:58:00Z"),
        json!({"started_by": two_new_commits(431)}),
    ))
}

fn stuck() -> Value {
    watcher(with(
        run("stuck", "2026-12-18T11:40:00Z"),
        json!({
            "ended": "2026-12-18T12:01:40Z", "started_by": two_new_commits(431),
            "question": {"text": "Where is the staging log?", "choices": []},
        }),
    ))
}

fn docs_checker() -> Value {
    let docs = bot(
        Some(SYNC),
        "docs-checker",
        "Check that each doc link works. Fix the broken ones.",
    );
    let mondays = json!({"face": "ghost", "trigger": {
        "by": "cron", "cron": "0 9 * * 1", "when": "Mondays at 09:00", "next": null,
    }});
    with(with_fields(docs, mondays), json!({"on": false}))
}

fn yours(name: &str, face: &str, goal: &str) -> Value {
    with_fields(bot(None, name, goal), json!({"face": face}))
}

fn deploy_status() -> Value {
    let deploy = yours(
        "deploy-status",
        "robot",
        "Tell me when the deploy on staging changes.",
    );
    let command =
        json!({"trigger": {"by": "command", "run": "./deploy-status.sh", "every_ms": 60000}});
    let newest = ended(
        "2026-12-18T11:19:00Z",
        "2026-12-18T11:20:00Z",
        "It is on staging.",
    );
    with(
        with_fields(deploy, command),
        json!({
            "newest": newest, "paused": "It started 12 times in an hour, so tako paused it.",
        }),
    )
}

fn release_notes() -> Value {
    let notes = yours("release-notes", "cat", "Write the notes of each release.");
    with(notes, json!({"missing_server": "linear"}))
}

fn every_state() -> Value {
    let bumps = with_fields(
        bot(Some(SYNC), "dependency-bumps", "Update our libraries."),
        json!({"face": "frog"}),
    );
    let inbox = ended(
        "2026-12-18T07:55:00Z",
        "2026-12-18T08:00:00Z",
        "3 emails need an answer",
    );
    let uptime = json!({
        "cant_check": {"why": "Sign in to GitHub", "last": "2026-12-11T10:00:00Z"},
        "newest": ended("2026-12-11T10:00:00Z", "2026-12-11T10:01:00Z", "It is up."),
    });
    json!({
        "bots": [
            stuck(),
            with(bumps, json!({"newest": run("working", "2026-12-18T11:58:00Z")})),
            docs_checker(),
            with(yours("inbox-triage", "cat", "Read my email."), json!({"newest": inbox})),
            deploy_status(),
            with(yours("notes-finder", "ghost", "Find my notes."), json!({"waits_in_line": true})),
            with(yours("uptime-watch", "frog", "Watch the site."), uptime),
            release_notes(),
        ],
        "not_trusted": [
            {"repo": "github.com/acme/web", "folder": sample_folder("web"), "count": 2},
        ],
    })
}

fn one(bot: Value) -> Option<Value> {
    Some(json!({"bots": [bot], "not_trusted": []}))
}

fn sync_service() -> Value {
    json!({
        "repos": [{"repo": SYNC, "folders": [sample_folder("sync-service")]}], "last_used": {},
    })
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    takod.set_reply(method::REPO_LIST, sync_service());
    takod.set_reply(method::SANDBOX_CHECK, look.sandbox.clone());
    match &look.list {
        Some(list) => takod.set_reply(method::BOT_LIST, list.clone()),
        None => {
            let error = tako_protocol::RpcError::internal("takod gave no answer.");
            takod.fail_with(method::BOT_LIST, error);
        }
    }
    takod.set_reply(method::BOT_MEMORY_LIST, look.memory.clone());
    takod.set_reply(method::MCP_SERVER_LIST, look.servers.clone());
    takod.set_reply(method::BOT_RUNS, json!({"runs": look.runs}));
    if let Some(updates) = &look.thread {
        takod.set_reply(method::SESSION_GET, chat::session());
        takod.set_reply(method::ARM_HISTORY, json!({"updates": updates}));
    }
    if let Some(changed) = look.changed {
        changed(&takod);
    }
    let connector = Arc::new(FakeConnector::new(takod, true));
    let window = open_workspace_of(look.size.0, look.size.1, connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        let page = workspace.bots_page().clone();
        page.update(cx, |page, _| page.set_the_clock(NOW));
        workspace.select(Selection::Page(Page::Bots), cx);
    });
    for does in look.does {
        change_workspace(window, &mut cx, |workspace, window, cx| {
            let page = workspace.bots_page().clone();
            page.update(cx, |page, cx| page.do_in_a_preview(does, window, cx));
        });
    }
    picture_of(&mut cx, window.into())
}

fn preview(look: &Look) {
    let light = render_look(ThemeMode::Light, look);
    let dark = render_look(ThemeMode::Dark, look);
    write_pictures(look.name, look.mockup, &light, &dark, &output_folder());
}

fn look(name: &'static str, list: Option<Value>) -> Look {
    Look {
        name,
        mockup: STATES,
        size: (SCREEN_WIDTH, SCREEN_HEIGHT),
        list,
        thread: None,
        runs: Vec::new(),
        memory: json!({"waiting": [], "facts": [], "changes": []}),
        sandbox: json!({"state": "ready"}),
        servers: json!({"servers": [], "found": [], "broken": []}),
        changed: None,
        does: &[],
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_list() {
    preview(&Look {
        mockup: BOTS,
        ..look("7-bots", Some(every_state()))
    });
    let narrow = |name, does| Look {
        size: NARROW,
        does,
        ..look(name, one(works()))
    };
    preview(&narrow("274-bots-narrow-list", &[]));
    preview(&narrow("274-bots-narrow-chat", &["select pr-watcher"]));
    preview(&look("274-bots-cant-list", None));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_goal() {
    preview(&look("274-bots-waits", one(waits())));
    preview(&look("274-bots-works", one(works())));
    preview(&look("274-bots-off", one(docs_checker())));
    preview(&look("274-bots-paused", one(deploy_status())));
    preview(&Look {
        sandbox: json!({"state": "missing", "reason": "sandbox-exec isn't on this Mac."}),
        ..look("274-bots-agent-sandbox", one(waits()))
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_trouble_and_menu() {
    preview(&look("274-bots-needs-a-server", one(release_notes())));
    let wrong = "\"hourly\" isn't a trigger. Use cron, heartbeat, or webhook.";
    let wrong = broken(docs_checker(), 4, wrong);
    preview(&look("274-bots-broken-file", one(wrong)));
    preview(&Look {
        does: &["open the menu"],
        ..look("274-bots-menu", one(waits()))
    });
}
