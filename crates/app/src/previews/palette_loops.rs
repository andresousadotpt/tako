use super::*;

const MOCKUP: &str = "build-your-own/230-palette-loops.png";
const TASK: &str = "login sometimes fails on the first try";

fn sample_loop_files() -> Vec<Value> {
    let stage = |name: &str| {
        json!({
            "kind": "stage", "name": name, "arms": [], "runs": "once", "model": null,
            "on_fail": null,
        })
    };
    let entries = ["read", "research", "plan", "write", "test"].map(stage);
    let file = |name: &str, intent: Option<&str>, place: Value| {
        json!({
            "name": name, "place": place,
            "content": {"loop": {
                "shown_name": null, "intent": intent, "learning": "auto", "model": null,
                "entries": entries,
            }},
        })
    };
    let shipped = [
        "feature", "debug", "refactor", "urgent", "research", "explore",
    ];
    let folder = sample_folder("sync-service");
    let of_the_repo = json!({"source": "repo", "folder": folder, "path": "careful.yaml"});
    shipped
        .map(|name| file(name, Some(name), json!({"source": "shipped"})))
        .into_iter()
        .chain([file("careful", None, of_the_repo)])
        .collect()
}

fn takod_with_loops() -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_reply(method::LOOP_LIST, json!({"files": sample_loop_files()}));
    takod
}

fn palette(text: &'static str) -> Screen {
    Screen {
        takod: takod_with_loops,
        palette: Some(text),
        ..Screen::session()
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn palette_loop_screens() {
    for (name, text) in [
        ("230-slash", "/"),
        ("230-part-of-a-name", "/de"),
        ("230-whole-name", "/debug "),
        (
            "230-loop-and-task",
            "/debug login sometimes fails on the first try",
        ),
        ("230-auto", TASK),
        ("230-no-such-loop", "/dbg login fails"),
    ] {
        preview_screen(name, MOCKUP, palette(text));
    }
    let picking = Screen {
        palette_state: PaletteState::ListsLoops,
        ..palette(TASK)
    };
    preview_screen("230-pick-a-loop", MOCKUP, picking);
}
