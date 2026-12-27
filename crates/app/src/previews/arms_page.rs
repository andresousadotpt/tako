use gpui::{InputEvent, MouseMoveEvent};
use tako_protocol::definition::NewDefinitionPlace;

use super::*;
use crate::arms_page::{ArmsPage, Show, Tab};
use crate::pages::Page;

const ARMS: &str = "build-your-own/13-arms.png";
const STATES: &str = "build-your-own/227-arms-and-loops-states.png";
const NOT_TRUSTED: &str = "build-your-own/228-arms-not-trusted.png";
const NARROW: f32 = 1164.;

type Change = fn(&mut ArmsPage, &mut Window, &mut Context<ArmsPage>);

#[derive(Clone, Copy)]
struct Look {
    name: &'static str,
    mockup: &'static str,
    width: f32,
    files: fn() -> Vec<Value>,
    off: fn() -> Value,
    trusts_api: bool,
    mouse: Option<(f32, f32)>,
    change: Change,
}

impl Look {
    fn of(name: &'static str) -> Look {
        Look {
            name,
            mockup: ARMS,
            width: SCREEN_WIDTH,
            files: arms,
            off: || json!([]),
            trusts_api: true,
            mouse: None,
            change: |_, _, _| {},
        }
    }

    fn not_trusted(name: &'static str, change: Change) -> Look {
        Look {
            mockup: NOT_TRUSTED,
            trusts_api: false,
            change,
            ..Look::of(name)
        }
    }

    fn state(name: &'static str) -> Look {
        Look {
            mockup: STATES,
            ..Look::of(name)
        }
    }
}

fn api() -> String {
    sample_folder("api").display().to_string()
}

fn shipped() -> Value {
    json!({"source": "shipped"})
}

fn yours(name: &str) -> Value {
    json!({"source": "yours", "path": format!("/Users/example/.tako/arms/{name}.yaml")})
}

fn in_api(name: &str) -> Value {
    json!({
        "source": "repo", "folder": api(),
        "path": format!("{}/.tako/{name}.yaml", api()),
    })
}

fn arm(name: &str, shown_name: &str, place: Value, tools: Value, model: Value) -> Value {
    json!({"name": name, "place": place, "content": {"arm": {
        "shown_name": shown_name, "tools": tools, "model": model, "replaces": null,
        "stage": null, "changes": [], "writes_plan": false,
    }}})
}

fn that_replaces(name: &str, tools: Value) -> Value {
    let model = json!({"agent": "claude-code", "name": "opus", "effort": "high"});
    let mut arm = arm(name, name, in_api(name), tools, model);
    arm["content"]["arm"]["replaces"] = json!("reviewer");
    arm
}

fn arms() -> Vec<Value> {
    let claude =
        |name: &str, effort: &str| json!({"agent": "claude-code", "name": name, "effort": effort});
    let mut researcher = arm(
        "researcher",
        "Researcher",
        yours("researcher"),
        json!(["read", "fetch"]),
        json!({"agent": "gemini-cli", "effort": "low"}),
    );
    researcher["content"]["arm"]["stage"] = json!("read");
    vec![
        arm(
            "reader",
            "Reader",
            shipped(),
            json!(["read"]),
            claude("sonnet", "low"),
        ),
        arm(
            "splitter",
            "Splitter",
            shipped(),
            json!(["read"]),
            claude("sonnet", "low"),
        ),
        arm(
            "writer",
            "Writer",
            shipped(),
            json!(["read", "edit", "run"]),
            json!({"agent": "codex", "effort": "high"}),
        ),
        arm(
            "tester",
            "Tester",
            shipped(),
            json!(["read", "edit", "run"]),
            json!(null),
        ),
        arm(
            "reviewer",
            "Reviewer",
            shipped(),
            json!(["read"]),
            claude("opus", "high"),
        ),
        researcher,
        that_replaces("rust-reviewer", json!(["read", "run"])),
    ]
}

fn broken(name: &str, folder: &str, line: u64, message: &str) -> Value {
    json!({"name": name, "place": in_api(&format!("{folder}/{name}")), "content": {"error": {
        "path": format!("{}/.tako/{folder}/{name}.yaml", api()),
        "line": line, "column": null, "message": message,
    }}})
}

fn arms_with_problems() -> Vec<Value> {
    let mut files = arms();
    files.push(that_replaces("ui-reviewer", json!(["read"])));
    files.push(broken(
        "rollback-check",
        "arms",
        3,
        "\"tool\" isn't a field of an arm. Did you mean \"tools\"?",
    ));
    files
}

fn arms_on_codex() -> Vec<Value> {
    let codex = || json!({"agent": "codex"});
    vec![
        arm(
            "reader",
            "Reader",
            yours("reader"),
            json!(["read"]),
            codex(),
        ),
        arm(
            "doc-writer",
            "Doc writer",
            yours("doc-writer"),
            json!(["read", "edit"]),
            codex(),
        ),
    ]
}

fn stage(name: &str, arm: &str) -> Value {
    json!({
        "kind": "stage", "name": name, "arms": [arm], "runs": "once",
        "model": null, "on_fail": null,
    })
}

fn loops() -> Vec<Value> {
    let shipped_loop = |name: &str, shown_name: &str, entries: Vec<Value>| {
        json!({"name": name, "place": shipped(), "content": {"loop": {
            "shown_name": shown_name, "intent": name, "learning": "auto",
            "model": null, "entries": entries,
        }}})
    };
    let you = || json!({"kind": "plan_gate"});
    let read = || stage("read", "reader");
    let plan = || stage("plan", "splitter");
    let write = || stage("write", "writer");
    let test = || stage("test", "tester");
    let review = || stage("review", "reviewer");
    let careful = json!({"name": "careful", "place": in_api("loops/careful"), "content": {"loop": {
        "shown_name": "Careful", "intent": null, "learning": "full",
        "model": {"agent": "claude-code", "name": "sonnet", "effort": "medium"},
        "entries": [read(), stage("research", "researcher"), plan(), you(), write(), test(), review(), you()],
    }}});
    vec![
        shipped_loop(
            "feature",
            "Feature",
            vec![read(), plan(), you(), write(), test(), review()],
        ),
        shipped_loop(
            "debug",
            "Debug",
            vec![plan(), stage("try", "tester"), you(), write(), test()],
        ),
        shipped_loop("refactor", "Refactor", vec![read(), you(), review()]),
        shipped_loop("urgent", "Urgent", vec![write(), test()]),
        shipped_loop("research", "Research", vec![read(), you(), review()]),
        shipped_loop("explore", "Explore", vec![read(), plan()]),
        careful,
        broken("nightly", "loops", 14, "No arm is named reveiwer."),
    ]
}

fn agent(name: &str, shown_name: &str, models: Value, hides_tools: Value) -> Value {
    json!({
        "name": name, "shown_name": shown_name, "source": "shipped", "state": "ready",
        "reason": null, "version": "1.0.0", "modes": ["ask"], "models": [],
        "model_names": models, "grayed_out_models": [], "efforts": [], "attach": null,
        "hides_tools": hides_tools, "has_sandbox": true,
    })
}

fn takod_with(look: &Look, mode: ThemeMode) -> Arc<FakeTakod> {
    let takod = sample_takod();
    let mut settings = appearance_setting(mode);
    settings.insert(
        "model".to_string(),
        json!({"agent": "claude-code", "name": "sonnet", "effort": "medium"}),
    );
    takod.set_settings_file(settings);
    takod.set_reply(
        method::REPO_LIST,
        json!({
            "repos": [
                {"repo": "github.com/acme/api", "folders": [sample_folder("api")]},
                {"repo": "github.com/acme/web", "folders": [sample_folder("web")]},
            ],
            "last_used": {api(): 2, sample_folder("web").display().to_string(): 1},
        }),
    );
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [
            agent("claude-code", "Claude Code", json!({"sonnet": "Sonnet 5.5", "opus": "Opus 5.5"}), json!(["edit", "run"])),
            agent("codex", "Codex", json!({}), json!([])),
            agent("gemini-cli", "Gemini CLI", json!({}), json!(["edit"])),
        ]}),
    );
    let shows = |file: &Value| look.trusts_api || file["place"]["source"] != "repo";
    let files: Vec<Value> = (look.files)().into_iter().filter(shows).collect();
    let loops: Vec<Value> = loops().into_iter().filter(shows).collect();
    let not_trusted = if look.trusts_api {
        json!([])
    } else {
        json!([api()])
    };
    takod.set_reply(
        method::ARM_FILE_LIST,
        json!({"files": files, "off": (look.off)(), "not_trusted": not_trusted}),
    );
    takod.set_reply(method::LOOP_LIST, json!({"files": loops}));
    takod
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let connector = Arc::new(FakeConnector::new(takod_with(look, mode), true));
    let window = open_workspace_of(look.width, SCREEN_HEIGHT, connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Selection::Session(SessionId("cache".to_string())), cx);
        workspace.select(Selection::Page(Page::ArmsAndLoops), cx);
    });
    let change = look.change;
    change_workspace(window, &mut cx, move |workspace, window, cx| {
        workspace
            .arms_page()
            .update(cx, |page, cx| change(page, window, cx));
    });
    if let Some((x, y)) = look.mouse {
        let moved = MouseMoveEvent {
            position: gpui::point(px(x), px(y)),
            ..MouseMoveEvent::default()
        };
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_event(moved.to_platform_input(), cx)
        })
        .expect("can't move the mouse");
        cx.run_until_parked();
    }
    picture_of(&mut cx, window.into())
}

fn preview(look: Look) {
    let light = render_look(ThemeMode::Light, &look);
    let dark = render_look(ThemeMode::Dark, &look);
    write_pictures(look.name, look.mockup, &light, &dark, &output_folder());
}

fn open_the_menu_of(
    arm: &str,
    page: &mut ArmsPage,
    window: &mut Window,
    cx: &mut Context<ArmsPage>,
) {
    page.open_off_menu(arm, Some(sample_folder("api")), window, cx);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn arms_tab_screens() {
    preview(Look {
        change: |page, window, cx| open_the_menu_of("writer", page, window, cx),
        ..Look::of("13-arms")
    });
    preview(Look {
        change: |page, _, cx| page.show(Show::AllRepos, cx),
        ..Look::of("13-all-repos")
    });
    preview(Look {
        change: |page, window, cx| page.open_repos_menu(window, cx),
        ..Look::of("13-pick-a-repo")
    });
    preview(Look {
        width: NARROW,
        files: arms_with_problems,
        ..Look::of("13-narrow")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn arms_and_loops_state_screens() {
    let loops = |name| Look {
        change: |page, _, cx| page.pick_tab(Tab::Loops, cx),
        ..Look::state(name)
    };
    preview(Look {
        mouse: Some((800., 300.)),
        ..loops("227-loops")
    });
    preview(Look {
        width: NARROW,
        ..loops("227-loops-narrow")
    });
    preview(Look {
        change: |page, window, cx| {
            page.pick_tab(Tab::Loops, cx);
            page.open_default_menu(window, cx);
        },
        ..Look::state("227-default-loop")
    });
    preview(Look {
        files: arms_with_problems,
        ..Look::state("227-problems")
    });
    preview(Look {
        off: || {
            json!([
                {"name": "splitter", "place": {"in": "you"}},
                {"name": "tester", "place": {"in": "repo", "folder": api()}},
            ])
        },
        change: |page, window, cx| open_the_menu_of("splitter", page, window, cx),
        ..Look::state("227-off")
    });
    preview(Look {
        change: |page, window, cx| page.search_for("sql", window, cx),
        ..Look::state("227-search")
    });
    preview(Look {
        files: arms_on_codex,
        ..Look::state("227-limits")
    });
    preview(Look {
        change: |page, window, cx| {
            page.open_an_empty_form(window, cx);
            page.name_the_new_file("rollback-check", window, cx);
            let folder = sample_folder("api");
            page.put_it_in(NewDefinitionPlace::Repo { folder }, cx);
        },
        ..Look::state("227-new-arm")
    });
    preview(Look {
        change: |page, window, cx| {
            page.pick_tab(Tab::Loops, cx);
            page.open_an_empty_form(window, cx);
            page.name_the_new_file("careful", window, cx);
        },
        ..Look::state("227-new-loop")
    });
    preview(Look {
        change: |page, window, cx| {
            page.pick_tab(Tab::Loops, cx);
            page.open_an_empty_form(window, cx);
            page.open_loops_menu(window, cx);
        },
        ..Look::state("227-loop-to-copy")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn arms_not_trusted_screens() {
    preview(Look::not_trusted("228-this-repo", |_, _, _| {}));
    preview(Look::not_trusted("228-loops", |page, _, cx| {
        page.pick_tab(Tab::Loops, cx)
    }));
    preview(Look::not_trusted("228-all-repos", |page, _, cx| {
        page.show(Show::AllRepos, cx)
    }));
    preview(Look::not_trusted("228-new-arm", |page, window, cx| {
        page.open_an_empty_form(window, cx);
        page.name_the_new_file("rollback-check", window, cx);
    }));
}
