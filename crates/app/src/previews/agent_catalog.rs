use gpui::Keystroke;
use tako_protocol::code;

use super::*;
use crate::settings_page::sections::Section;

const PROMPT: &str = "Add retry to the sync client.";
const CODEX: &str = "codex-1";
const ADD_AGENT: &str = "repos-and-settings/257-add-agent.png";
const GETTING_AN_AGENT: &str = "repos-and-settings/258-getting-an-agent.png";

type Change = fn(&mut Workspace, &mut Window, &mut Context<Workspace>);

#[derive(Clone, Copy)]
struct Look {
    name: &'static str,
    mockup: &'static str,
    agents: fn() -> Vec<Value>,
    catalog: fn() -> Value,
    change: Change,
    keys: &'static str,
    arms_on_it: u64,
    fetching: &'static [(&'static str, u64, u64)],
}

fn listed(name: &str, shown_name: &str, group: &str, state: &str, more: Value) -> Value {
    let mut agent = json!({
        "name": name,
        "shown_name": shown_name,
        "group": group,
        "state": state,
        "reason": null,
        "version": "1.0.0",
        "maker": null,
        "license": null,
        "page": "https://example.com/agent",
        "bytes": null,
    });
    for (field, value) in more.as_object().cloned().unwrap_or_default() {
        agent[field] = value;
    }
    agent
}

fn made_by(maker: &str, license: &str, megabytes: u64) -> Value {
    json!({"maker": maker, "license": license, "bytes": megabytes * 1_000_000})
}

fn reason(reason: &str) -> Value {
    json!({"reason": reason})
}

fn catalog_of(more: Vec<Value>, is_offline: bool) -> Value {
    let mut agents = vec![
        listed(
            "claude-code",
            "Claude Code",
            "tested",
            "yours",
            json!({"version": "2.1.358"}),
        ),
        listed(
            "codex",
            "Codex",
            "tested",
            "yours",
            json!({"version": "0.181.0"}),
        ),
        listed(
            "opencode",
            "OpenCode",
            "tested",
            "yours",
            json!({"version": "2.7.0"}),
        ),
    ];
    agents.extend(more);
    json!({"agents": agents, "read_at": "2026-12-28T10:00:00Z", "is_offline": is_offline})
}

fn more_agents() -> Vec<Value> {
    let mut agents = vec![
        listed(
            "cline",
            "Cline",
            "more",
            "can_install",
            made_by("Cline", "Apache-2.0", 45),
        ),
        listed(
            "goose",
            "goose",
            "more",
            "can_install",
            made_by("Block", "Apache-2.0", 71),
        ),
        listed(
            "vibe",
            "Mistral Vibe",
            "more",
            "can_install",
            made_by("Mistral AI", "Apache-2.0", 52),
        ),
        listed(
            "cursor",
            "Cursor",
            "more",
            "cant_install",
            reason("No checksum: tako can't check it"),
        ),
    ];
    agents.extend((5..=38).map(|number| {
        let name = format!("agent-{number}");
        listed(
            &name,
            &name,
            "more",
            "can_install",
            made_by("Example", "MIT", number),
        )
    }));
    agents
}

fn online() -> Value {
    catalog_of(more_agents(), false)
}

fn offline() -> Value {
    catalog_of(more_agents(), true)
}

fn installing_and_failed() -> Value {
    let more = vec![
        listed(
            "cline",
            "Cline",
            "more",
            "installing",
            made_by("Cline", "Apache-2.0", 62),
        ),
        listed(
            "goose",
            "goose",
            "more",
            "failed",
            reason("The download isn't what its maker published. tako deleted it."),
        ),
        listed(
            "vibe",
            "Mistral Vibe",
            "more",
            "failed",
            reason("No space left on this Mac. It needs 45 MB."),
        ),
        listed(
            "grok",
            "Grok Build",
            "more",
            "installed",
            json!({"version": "1.2.0"}),
        ),
    ];
    catalog_of(more, false)
}

fn the_first_failed() -> Value {
    let mut catalog = offline();
    catalog["agents"][0]["state"] = json!("failed");
    catalog["agents"][0]["reason"] = json!("No space left on this Mac. It needs 381 MB.");
    catalog
}

fn agent(name: &str, shown_name: &str, more: Value) -> Value {
    let mut agent = sample_agent(name, shown_name);
    for (field, value) in more.as_object().cloned().unwrap_or_default() {
        agent[field] = value;
    }
    agent
}

fn on_this_mac() -> Vec<Value> {
    vec![
        agent(
            "claude-code",
            "Claude Code",
            json!({"copy": "yours", "version": "2.1.358"}),
        ),
        agent(
            "codex",
            "Codex",
            json!({"copy": "takos", "version": "0.178.0"}),
        ),
        agent(
            "opencode",
            "OpenCode",
            json!({"copy": "yours", "is_signed_out": true, "can_sign_in": true}),
        ),
        agent(
            "goose",
            "goose",
            json!({"copy": "takos", "source": "installed", "version": "1.64.0", "update": "1.65.0"}),
        ),
    ]
}

fn none_on_this_mac() -> Vec<Value> {
    let missing =
        |megabytes: u64| json!({"state": "not_installed", "copy_bytes": megabytes * 1_000_000});
    vec![
        agent("claude-code", "Claude Code", missing(381)),
        agent("codex", "Codex", missing(395)),
        agent("opencode", "OpenCode", missing(74)),
    ]
}

fn installing_the_first() -> Vec<Value> {
    let mut agents = none_on_this_mac();
    agents[0]["state"] = json!("fetching");
    agents
}

fn too_old() -> Vec<Value> {
    let mut agents = none_on_this_mac();
    agents[1]["state"] = json!("too_old");
    agents[1]["reason"] = json!("You have v0.162.1, and tako needs v0.178.0 or newer.");
    agents
}

fn takod_of(look: &Look) -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_reply(method::AGENT_LIST, json!({"agents": (look.agents)()}));
    takod.set_reply(method::AGENT_CATALOG, (look.catalog)());
    takod.set_reply(method::AGENT_USED_BY, json!({"arms": look.arms_on_it}));
    let mut arm = sample_arm(CODEX, "codex", false);
    arm["state"] = json!("failed");
    arm["failure"] = json!({
        "arm": CODEX,
        "code": code::AGENT_SIGNED_OUT,
        "message": "Codex isn't signed in. Sign in with its own CLI.",
        "stderr": "",
        "at": "2026-12-30T09:42:00Z",
    });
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

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let takod = takod_of(look);
    takod.set_settings_file(appearance_setting(mode));
    let connector = Arc::new(FakeConnector::new(takod.clone(), true));
    let window = open_workspace(connector, &mut cx);
    change_workspace(window, &mut cx, look.change);
    for (agent, bytes, total) in look.fetching {
        let progress = json!({"agent": agent, "bytes": bytes, "total_bytes": total});
        takod.notify_app(method::AGENT_FETCHING, Some(progress));
    }
    cx.run_until_parked();
    for key in look.keys.split_whitespace() {
        let key = Keystroke::parse(key).expect("the keystroke doesn't parse");
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_keystroke(key, cx)
        })
        .expect("can't press the key");
        cx.run_until_parked();
    }
    picture_of(&mut cx, window.into())
}

fn preview(look: Look) {
    let light = render_look(ThemeMode::Light, &look);
    let dark = render_look(ThemeMode::Dark, &look);
    write_pictures(look.name, look.mockup, &light, &dark, &output_folder());
}

const THE_LIST: Look = Look {
    name: "257-the-list",
    mockup: ADD_AGENT,
    agents: on_this_mac,
    catalog: online,
    change: |workspace, window, cx| workspace.open_the_agent_catalog(window, cx),
    keys: "",
    arms_on_it: 1,
    fetching: &[],
};

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn the_list_of_agents() {
    preview(THE_LIST);
    preview(Look {
        name: "258-installing-and-failed",
        mockup: GETTING_AN_AGENT,
        catalog: installing_and_failed,
        fetching: &[("cline", 31_000_000, 62_000_000)],
        ..THE_LIST
    });
    preview(Look {
        name: "258-no-match",
        mockup: GETTING_AN_AGENT,
        keys: "a i d e r",
        ..THE_LIST
    });
    preview(Look {
        name: "258-offline",
        mockup: GETTING_AN_AGENT,
        catalog: offline,
        ..THE_LIST
    });
}

fn open_agents_settings(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    workspace.open_settings(None, window, cx);
    workspace.settings_page().update(cx, |page, cx| {
        page.pick_section(Section::AgentsAndModels, window, cx)
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn your_agents_in_settings() {
    let settings = Look {
        name: "258-settings",
        mockup: GETTING_AN_AGENT,
        change: open_agents_settings,
        ..THE_LIST
    };
    preview(settings);
    preview(Look {
        name: "258-settings-removing",
        change: |workspace, window, cx| {
            open_agents_settings(workspace, window, cx);
            workspace
                .settings_page()
                .update(cx, |page, cx| page.ask_to_remove("codex", cx));
        },
        ..settings
    });
    preview(Look {
        name: "258-settings-removing-unused",
        change: |workspace, window, cx| {
            open_agents_settings(workspace, window, cx);
            workspace
                .settings_page()
                .update(cx, |page, cx| page.ask_to_remove("codex", cx));
        },
        arms_on_it: 0,
        ..settings
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn a_new_session_with_no_agent() {
    let no_agent = Look {
        name: "258-no-agent",
        mockup: GETTING_AN_AGENT,
        agents: none_on_this_mac,
        change: |workspace, window, cx| {
            workspace.select(Selection::Home, cx);
            workspace
                .new_session_view()
                .update(cx, |view, cx| view.type_text(PROMPT, window, cx));
        },
        ..THE_LIST
    };
    preview(no_agent);
    preview(Look {
        name: "258-installing",
        agents: installing_the_first,
        fetching: &[("claude-code", 140_000_000, 381_000_000)],
        ..no_agent
    });
    preview(Look {
        name: "258-no-agent-failed",
        catalog: the_first_failed,
        ..no_agent
    });
    preview(Look {
        name: "258-too-old",
        agents: too_old,
        ..no_agent
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn an_arm_that_needs_a_sign_in() {
    preview(Look {
        name: "258-sign-in",
        mockup: GETTING_AN_AGENT,
        agents: || vec![agent("codex", "Codex", json!({"can_sign_in": true}))],
        change: |workspace, _, cx| {
            workspace.select(Screen::session().selection, cx);
            workspace.session_view().update(cx, |view, cx| {
                view.pick(Target::Arm(ArmId(CODEX.to_string())), cx)
            });
        },
        ..THE_LIST
    });
}
