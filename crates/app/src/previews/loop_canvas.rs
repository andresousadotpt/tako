use tako_protocol::RpcError;
use tako_protocol::definition::DefinitionPlace;

use super::plan::Act;
use super::*;
use crate::loop_canvas::{LoopCanvas, Picked};
use crate::pages::Page;

const CANVAS: &str = "build-your-own/14-loop-canvas.png";
const MOVE: &str = "build-your-own/247-move-an-arm.png";
const STATES: &str = "build-your-own/232-edit-on-the-canvas.png";
const TEXT: &str = "name: feature
shown_name: Feature
intent: feature
model:
    name: sonnet
    effort: medium
stages:
    - stage: read
      arms: [reader, researcher]
    - stage: plan
      arms: [splitter]
    - gate: plan
    - stage: write
      arms: [writer]
      per: repo
    - stage: test
      arms: [tester]
    - stage: review
      model:
          name: opus
          effort: high
      arms:
          - reviewer
          - rollback-check
      on_fail:
          back_to: write
          max: 2
";
const LINES: [(u64, u64); 6] = [(8, 9), (10, 11), (12, 12), (13, 15), (16, 17), (18, 27)];

fn path() -> String {
    let home = std::env::home_dir().unwrap_or_default();
    home.join(".tako/loops/feature.yaml").display().to_string()
}

type Change = fn(&mut LoopCanvas, &mut Window, &mut Context<LoopCanvas>);

#[derive(Clone, Copy)]
struct Drag {
    from: (f32, f32),
    to: (f32, f32),
}

#[derive(Clone, Copy)]
struct Look {
    name: &'static str,
    mockup: &'static str,
    width: f32,
    height: f32,
    is_shipped: bool,
    refusal: Option<fn() -> RpcError>,
    saved: fn() -> Value,
    drag: Option<Drag>,
    change: Change,
}

impl Look {
    fn of(name: &'static str, change: Change) -> Look {
        Look {
            name,
            mockup: STATES,
            width: SCREEN_WIDTH,
            height: SCREEN_HEIGHT,
            is_shipped: false,
            refusal: None,
            saved: || loop_text(TEXT, content(entries())),
            drag: None,
            change,
        }
    }
}

fn claude(name: &str, effort: &str) -> Value {
    json!({"agent": "claude-code", "name": name, "effort": effort})
}

fn arm(name: &str, shown_name: &str, place: Value, model: Value, replaces: Value) -> Value {
    json!({"name": name, "place": place, "content": {"arm": {
        "shown_name": shown_name, "tools": ["read"], "model": model, "replaces": replaces,
        "stage": null, "changes": [], "writes_plan": false,
    }}})
}

fn arms() -> Value {
    let shipped = |name: &str, shown_name: &str, model: Value| {
        arm(
            name,
            shown_name,
            json!({"source": "shipped"}),
            model,
            Value::Null,
        )
    };
    let yours = |name: &str, shown_name: &str, model: Value| {
        let place = json!({
            "source": "yours", "path": format!("/Users/example/.tako/arms/{name}.yaml"),
        });
        arm(name, shown_name, place, model, Value::Null)
    };
    let api = sample_folder("api").display().to_string();
    let in_api = json!({
        "source": "repo", "folder": api, "path": format!("{api}/.tako/arms/rust-reviewer.yaml"),
    });
    json!({"files": [
        shipped("reader", "Reader", claude("sonnet", "low")),
        shipped("splitter", "Splitter", claude("sonnet", "low")),
        shipped("writer", "Writer", json!({"agent": "codex"})),
        shipped("tester", "Tester", Value::Null),
        shipped("reviewer", "Reviewer", Value::Null),
        shipped("explainer", "Explainer", Value::Null),
        yours("researcher", "Researcher", json!({"agent": "gemini-cli"})),
        yours("migrator", "Migrator", claude("sonnet", "low")),
        yours("docs-writer", "Docs writer", Value::Null),
        yours("rollback-check", "Rollback check", claude("sonnet", "low")),
        arm("rust-reviewer", "Rust reviewer", in_api, Value::Null, json!("reviewer")),
    ], "off": [], "not_trusted": []})
}

fn stage(name: &str, arms: &[&str]) -> Value {
    json!({
        "kind": "stage", "name": name, "arms": arms, "runs": "once",
        "model": null, "on_fail": null,
    })
}

fn entries() -> Vec<Value> {
    let mut write = stage("write", &["writer"]);
    write["runs"] = json!("per_repo");
    let mut review = stage("review", &["reviewer", "rollback-check"]);
    review["model"] = claude("opus", "high");
    review["on_fail"] = json!({"stage": "write", "most_times": 2});
    vec![
        stage("read", &["reader", "researcher"]),
        stage("plan", &["splitter"]),
        json!({"kind": "plan_gate"}),
        write,
        stage("test", &["tester"]),
        review,
    ]
}

fn content(entries: Vec<Value>) -> Value {
    json!({"loop": {
        "shown_name": "Feature", "intent": "feature", "learning": "auto",
        "model": claude("sonnet", "medium"), "entries": entries,
    }})
}

fn loop_text(text: &str, content: Value) -> Value {
    let lines: Vec<Value> = LINES
        .iter()
        .map(|(first, last)| json!({"first": first, "last": last}))
        .collect();
    json!({
        "path": path(), "text": text, "hash": text.len().to_string(), "content": content,
        "entry_lines": lines,
    })
}

fn agent(name: &str, shown_name: &str, models: Value) -> Value {
    json!({
        "name": name, "shown_name": shown_name, "source": "shipped", "state": "ready",
        "reason": null, "version": "1.0.0", "modes": ["ask"], "models": [],
        "model_names": models, "grayed_out_models": [], "efforts": [], "attach": null,
        "hides_tools": [], "has_sandbox": true,
    })
}

fn takod_with(look: &Look, mode: ThemeMode) -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [
            agent("claude-code", "Claude Code", json!({"sonnet": "Sonnet 5.5", "opus": "Opus 5.5"})),
            agent("codex", "Codex", json!({})),
            agent("gemini-cli", "Gemini CLI", json!({})),
        ]}),
    );
    takod.set_reply(method::ARM_FILE_LIST, arms());
    let mut read = loop_text(TEXT, content(entries()));
    if look.is_shipped {
        read["path"] = Value::Null;
    }
    takod.set_reply(method::LOOP_READ, read);
    match look.refusal {
        Some(refusal) => takod.fail_with(method::LOOP_CHANGE, refusal()),
        None => takod.set_reply(method::LOOP_CHANGE, (look.saved)()),
    }
    takod
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let connector = Arc::new(FakeConnector::new(takod_with(look, mode), true));
    let window = open_workspace_of(look.width, look.height, connector, &mut cx);
    let place = match look.is_shipped {
        true => DefinitionPlace::Shipped,
        false => DefinitionPlace::Yours {
            path: path().into(),
        },
    };
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Selection::Page(Page::ArmsAndLoops), cx);
    });
    change_workspace(window, &mut cx, move |workspace, window, cx| {
        workspace.arms_page().update(cx, |page, cx| {
            page.open_the_canvas("feature", &place, window, cx);
        });
    });
    let change = look.change;
    change_workspace(window, &mut cx, move |workspace, window, cx| {
        let canvas = workspace.arms_page().read(cx).canvas();
        if let Some(canvas) = canvas {
            canvas.update(cx, |canvas, cx| change(canvas, window, cx));
        }
    });
    let drag = look.drag.into_iter().flat_map(|drag| {
        let ((x, y), (to_x, to_y)) = (drag.from, drag.to);
        [Act::Hold(x, y), Act::DragTo(to_x, to_y)]
    });
    for event in drag.flat_map(Act::events) {
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_event(event, cx)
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

fn pick_the_rollback_check(
    canvas: &mut LoopCanvas,
    window: &mut Window,
    cx: &mut Context<LoopCanvas>,
) {
    let picked = Picked::Arm {
        at: 5,
        arm: "rollback-check".to_string(),
    };
    canvas.pick_a_part(picked, window, cx);
}

fn pick_the_review(canvas: &mut LoopCanvas, window: &mut Window, cx: &mut Context<LoopCanvas>) {
    canvas.pick_a_part(Picked::Entry { at: 5 }, window, cx);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn loop_canvas_screens() {
    preview(Look {
        mockup: CANVAS,
        ..Look::of("14-loop-canvas", pick_the_rollback_check)
    });
    preview(Look::of("232-stage", pick_the_review));
    preview(Look::of("232-gate", |canvas, window, cx| {
        canvas.pick_a_part(Picked::Entry { at: 2 }, window, cx);
    }));
    preview(Look {
        is_shipped: true,
        ..Look::of("232-shipped", |_, _, _| {})
    });
    preview(Look {
        drag: Some(Drag {
            from: (525., 827.),
            to: (770., 385.),
        }),
        ..Look::of("232-drag", |_, _, _| {})
    });
    preview(Look::of("232-new-stage", |canvas, window, cx| {
        canvas.name_a_stage("check-rollback", window, cx);
    }));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn loop_canvas_notices() {
    preview(Look::of("232-mistake", |canvas, window, cx| {
        let wrong = TEXT.replace("- reviewer", "- reveiwer");
        let mut entries = entries();
        entries[5]["arms"] = json!(["reveiwer", "rollback-check"]);
        let read = serde_json::from_value(loop_text(&wrong, content(entries)));
        canvas.show_what_was_read(read.expect("the loop reads"), window, cx);
    }));
    preview(Look {
        refusal: Some(RpcError::loop_changed),
        ..Look::of("232-left-out", |canvas, window, cx| {
            canvas.drop_on_a_stage("migrator", 4, window, cx);
        })
    });
    preview(Look {
        refusal: Some(|| {
            RpcError::invalid_request("The review stage goes back to write. Change that first.")
        }),
        ..Look::of("232-refused", |canvas, window, cx| {
            canvas.drop_on_a_stage("migrator", 4, window, cx);
        })
    });
    preview(Look {
        width: 1000.,
        height: 700.,
        ..Look::of("14-narrow", pick_the_review)
    });
}

fn with_the_rollback_check_in_test() -> Value {
    let text = TEXT
        .replace("[tester]", "[tester, rollback-check]")
        .replace("          - rollback-check\n", "");
    let mut entries = entries();
    entries[4]["arms"] = json!(["tester", "rollback-check"]);
    entries[5]["arms"] = json!(["reviewer"]);
    loop_text(&text, content(entries))
}

fn move_the_rollback_check(
    canvas: &mut LoopCanvas,
    window: &mut Window,
    cx: &mut Context<LoopCanvas>,
) {
    canvas.move_an_arm("rollback-check", 5, Some(4), window, cx);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn loop_canvas_moves() {
    let look = |name: &'static str, change: Change| Look {
        mockup: MOVE,
        ..Look::of(name, change)
    };
    let drag = |name: &'static str, from: (f32, f32), to: (f32, f32)| Look {
        drag: Some(Drag { from, to }),
        ..look(name, |_, _, _| {})
    };
    preview(drag("247-drag", (958., 390.), (748., 375.)));
    preview(drag("247-last-arm", (821., 374.), (870., 387.)));
    preview(Look {
        saved: with_the_rollback_check_in_test,
        ..look("247-moved", move_the_rollback_check)
    });
    preview(look("247-last-arm-moved", |canvas, window, cx| {
        canvas.move_an_arm("tester", 4, Some(5), window, cx);
    }));
    preview(look("247-stays", |canvas, window, cx| {
        canvas.move_an_arm("writer", 3, Some(4), window, cx);
    }));
    preview(look("247-panel", |canvas, window, cx| {
        pick_the_rollback_check(canvas, window, cx);
        canvas.open_the_stages_of_the_arm(window, cx);
    }));
    preview(look("247-new-stage", |canvas, window, cx| {
        canvas.move_an_arm("rollback-check", 5, None, window, cx);
    }));
    preview(look("247-another-model", |canvas, window, cx| {
        canvas.move_an_arm("reviewer", 5, Some(4), window, cx);
    }));
}
