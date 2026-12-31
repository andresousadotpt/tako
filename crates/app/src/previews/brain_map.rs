use tako_protocol::code::INTERNAL_ERROR;

use super::*;
use crate::brain_map::View;
use crate::pages::Page;

const REPO_MAP: &str = "learn-a-new-codebase/267-repo-map-states.png";
const GRAPH: &str = "learn-a-new-codebase/268-graph-states.png";
const NARROW: f32 = 940.;
const SYNC: &str = "github.com/acme/sync-service";
const WEB: &str = "github.com/acme/web";
const API: &str = "github.com/acme/api";

struct MapLook {
    name: &'static str,
    width: f32,
    repos: Vec<Value>,
    map: Result<Value, &'static str>,
    opened: &'static str,
    picked: Option<&'static str>,
}

fn ago(days: i64) -> String {
    let ago = jiff::ZonedDateTime::now().checked_sub(jiff::Span::new().days(days));
    ago.expect("a day").timestamp().to_string()
}

fn on_the_map(repo: &str, known_percent: Option<u8>, this_month: bool) -> Value {
    json!({"repo": repo, "this_month": this_month, "known_percent": known_percent})
}

fn area(path: &str, files: u32, lines: u32, level: u8, days: i64, who: &str) -> Value {
    let by_you = who == "You";
    let by_arm = (!by_you).then_some(who);
    json!({
        "path": path, "files": files, "lines": lines, "level": level,
        "you_wrote_most": level == 5, "you_opened_one": level > 0,
        "black_boxes": if level == 0 { files } else { 0 },
        "is_high_stakes": path == "src/auth/",
        "last_change": {"at": ago(days), "by_arm": by_arm, "by_you": by_you},
    })
}

fn boxes() -> Vec<Value> {
    let mut boxes = vec![
        area("src/auth/", 9, 640, 0, 8, "Writer"),
        area("src/sync/", 31, 520, 4, 1, "Writer"),
        area("src/db/", 12, 330, 5, 15, "You"),
        area("src/ui/", 22, 280, 2, 3, "Writer"),
        area("src/lib/", 4, 140, 3, 120, "You"),
    ];
    for file in 0..12 {
        boxes.push(area(&format!("src/file-{file}.ts"), 1, 10, 0, 9, "Writer"));
    }
    boxes
}

fn map() -> Value {
    json!({
        "counted": {"kind": "counted"}, "known_percent": 58, "unread_percent": 31,
        "cant_save": null, "boxes": boxes(), "smaller_boxes": 0, "smaller_lines": 0,
        "rows": [
            area("src/auth/", 9, 640, 0, 8, "Writer"),
            area("src/sync/queue.ts", 1, 90, 1, 3, "Writer"),
            area("src/lib/net.ts", 1, 212, 4, 120, "You"),
            area("src/db/", 12, 330, 5, 15, "You"),
        ],
        "files_and_folders": 214,
    })
}

fn all_new() -> Value {
    let mut map = map();
    map["known_percent"] = json!(0);
    map["unread_percent"] = json!(0);
    let boxes = map["boxes"].as_array_mut().expect("boxes");
    for own in boxes {
        own["level"] = json!(0);
        own["you_opened_one"] = json!(false);
        own["black_boxes"] = json!(0);
    }
    map["rows"] = json!([map["boxes"][0], map["boxes"][1]]);
    map
}

fn with(change: impl FnOnce(&mut Value)) -> Value {
    let mut map = map();
    change(&mut map);
    map
}

fn known_well() -> Value {
    json!({
        "level": 4, "is_known": true, "check_is_due": true, "last_proven": ago(100),
        "skill_dial": "small", "abilities": [], "weakest": "understanding", "calibration": [],
        "tasks_you_took_part_in": {"tasks": 0, "percent": null}, "black_boxes": 0, "debts": 0,
        "practice_items": 2, "about": null, "shows_up": [],
    })
}

fn render_look(mode: ThemeMode, look: &MapLook) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    takod.set_reply(method::LEARNER_REPOS, json!({"repos": look.repos}));
    takod.set_reply(method::LEARNER_AREA, known_well());
    match &look.map {
        Ok(map) => takod.set_reply(method::LEARNER_MAP, map.clone()),
        Err(why) => takod.fail_with(method::LEARNER_MAP, RpcError::new(INTERNAL_ERROR, *why)),
    }
    let connector = Arc::new(FakeConnector::new(takod.clone(), true));
    let window = open_workspace_of(look.width, SCREEN_HEIGHT, connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Selection::Page(Page::BrainMap), cx);
    });
    change_workspace(window, &mut cx, |workspace, window, cx| {
        let page = workspace.brain_map().clone();
        page.update(cx, |page, cx| {
            page.show_the(View::RepoMap, cx);
            page.open_the_folder(look.opened.to_string(), window, cx);
        });
    });
    if let Some(path) = look.picked {
        change_workspace(window, &mut cx, |workspace, window, cx| {
            let page = workspace.brain_map().clone();
            page.update(cx, |page, cx| page.pick_the_path(path, window, cx));
        });
    }
    picture_of(&mut cx, window.into())
}

fn preview(look: &MapLook) {
    let light = render_look(ThemeMode::Light, look);
    let dark = render_look(ThemeMode::Dark, look);
    write_pictures(look.name, REPO_MAP, &light, &dark, &output_folder());
}

fn look(name: &'static str) -> MapLook {
    MapLook {
        name,
        width: SCREEN_WIDTH,
        repos: vec![
            on_the_map(SYNC, Some(58), true),
            on_the_map(WEB, Some(0), true),
        ],
        map: Ok(map()),
        opened: "src/",
        picked: None,
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn repo_map_screens() {
    preview(&MapLook {
        picked: Some("src/auth/"),
        ..look("267-repo-map")
    });
    preview(&MapLook {
        repos: vec![on_the_map(WEB, Some(0), true)],
        map: Ok(all_new()),
        ..look("267-new-repo")
    });
    preview(&MapLook {
        width: NARROW,
        picked: Some("src/auth/"),
        ..look("267-narrow-card")
    });
    preview(&MapLook {
        width: NARROW,
        ..look("267-narrow-list")
    });
    preview(&MapLook {
        width: NARROW,
        map: Ok(with(|map| {
            map["cant_save"] = json!("No space left on device")
        })),
        ..look("267-cant-save")
    });
    let why = "git: detected dubious ownership in repository";
    preview(&MapLook {
        width: NARROW,
        map: Ok(with(|map| {
            map["counted"] = json!({"kind": "cant_count", "why": why});
        })),
        ..look("267-cant-count")
    });
    preview(&MapLook {
        width: NARROW,
        map: Ok(with(|map| map["counted"] = json!({"kind": "counting"}))),
        ..look("267-counting")
    });
    preview(&MapLook {
        picked: Some("src/lib/net.ts"),
        ..look("267-known")
    });
}

struct GraphLook {
    name: &'static str,
    width: f32,
    graph: Result<Value, &'static str>,
    replay: Option<Value>,
    search: &'static str,
    picked: Option<&'static str>,
}

fn code(repo: &str, path: &str, level: u8) -> Value {
    json!({"kind": "code", "repo": repo, "path": path, "level": level})
}

fn concept(name: &str, level: u8) -> Value {
    json!({"kind": "concept", "name": name, "level": level})
}

fn tagged(from: u32, to: u32) -> Value {
    json!({"from": from, "to": to, "kind": "tag"})
}

fn graph() -> Value {
    let links = [
        (6, 0),
        (6, 2),
        (7, 1),
        (7, 2),
        (8, 2),
        (8, 0),
        (9, 4),
        (10, 4),
        (10, 5),
    ];
    let mut links: Vec<Value> = links.map(|(from, to)| tagged(from, to)).into();
    links.push(json!({"from": 0, "to": 1, "kind": "import"}));
    links.push(json!({"from": 6, "to": 3, "kind": "bridge", "known_in": SYNC}));
    json!({
        "repos": 128, "worked_on": 4, "known_percent": 40, "concepts": 5,
        "open": [SYNC, WEB],
        "other_repos": [
            "github.com/acme/billing", "github.com/acme/docs-site", "github.com/acme/mobile",
        ],
        "more_repos": 121,
        "nodes": [
            code(SYNC, "src/sync/client.ts", 4), code(SYNC, "src/sync/queue.ts", 3),
            code(SYNC, "src/lib/net.ts", 3), code(WEB, "src/lib/fetch.ts", 0),
            code(WEB, "src/components/SyncBanner.tsx", 2), code(WEB, "pages/", 2),
            concept("Retries", 4), concept("Caching", 2), concept("Idempotency", 3),
            concept("OAuth", 0), concept("React hooks", 2),
            {"kind": "closed_repo", "repo": API, "known_percent": 22, "areas": 31},
        ],
        "links": links,
        "shown": {"changed_this_week": 12, "you_know": 31, "with_your_notes": 96},
    })
}

fn first_day() -> Value {
    json!({
        "repos": 1, "worked_on": 1, "known_percent": 0, "concepts": 0,
        "open": [WEB], "other_repos": [], "more_repos": 0,
        "nodes": [code(WEB, "src/", 0), code(WEB, "lib/", 0), code(WEB, "pages/", 0)],
        "links": [],
        "shown": {"changed_this_week": 0, "you_know": 0, "with_your_notes": 0},
    })
}

fn many_repos() -> Value {
    let mut graph = graph();
    let mut nodes = Vec::new();
    let mut links = Vec::new();
    let open: Vec<String> = (0..6)
        .map(|repo| format!("github.com/acme/repo-{repo}"))
        .collect();
    for repo in &open {
        for file in 0..12_u8 {
            nodes.push(code(repo, &format!("src/part-{file}/index.ts"), file % 6));
        }
    }
    for own in 0..30_u32 {
        links.push(tagged(72 + own, (own * 7) % 72));
        links.push(tagged(72 + own, (own * 11 + 3) % 72));
        nodes.push(concept(&format!("Concept {own}"), (own % 6) as u8));
    }
    for repo in 0..4 {
        let repo = format!("github.com/acme/closed-{repo}");
        nodes.push(json!({"kind": "closed_repo", "repo": repo, "known_percent": 9, "areas": 14}));
    }
    graph["open"] = json!(open);
    graph["nodes"] = json!(nodes);
    graph["links"] = json!(links);
    graph
}

fn retries() -> Value {
    let mut retries = known_well();
    retries["check_is_due"] = json!(false);
    retries["last_proven"] = json!(ago(0));
    retries["about"] = json!("Try again when a call fails, and wait longer each time.");
    retries["shows_up"] = json!([
        {"repo": SYNC, "path": "src/sync/client.ts", "level": 4},
        {"repo": API, "path": "jobs/worker.ts", "level": 2},
        {"repo": WEB, "path": "lib/fetch.ts", "level": 0},
    ]);
    retries
}

fn week() -> Value {
    json!({"steps": [{
        "at": ago(5),
        "why": {"kind": "answered", "question": "guess", "was_right": true},
        "moved": [{"area": {"kind": "concept", "name": "Retries"}, "before": 3, "after": 4}],
    }]})
}

fn render_graph(mode: ThemeMode, look: &GraphLook) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    let repos = [
        on_the_map(SYNC, Some(58), true),
        on_the_map(API, Some(22), true),
        on_the_map(WEB, Some(31), true),
    ];
    takod.set_reply(method::LEARNER_REPOS, json!({"repos": repos}));
    takod.set_reply(method::LEARNER_AREA, retries());
    match &look.graph {
        Ok(graph) => takod.set_reply(method::LEARNER_GRAPH, graph.clone()),
        Err(why) => takod.fail_with(method::LEARNER_GRAPH, RpcError::new(INTERNAL_ERROR, *why)),
    }
    if let Some(week) = &look.replay {
        takod.set_reply(method::LEARNER_REPLAY, week.clone());
    }
    let connector = Arc::new(FakeConnector::new(takod.clone(), true));
    let window = open_workspace_of(look.width, SCREEN_HEIGHT, connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Selection::Page(Page::BrainMap), cx);
    });
    change_workspace(window, &mut cx, |workspace, window, cx| {
        let page = workspace.brain_map().clone();
        page.update(cx, |page, cx| {
            if let Some(name) = look.picked {
                page.pick_the_concept(name, cx);
            }
            if !look.search.is_empty() {
                page.search_the_graph(look.search, window, cx);
            }
            if look.replay.is_some() {
                page.play_the_week(cx);
            }
        });
    });
    picture_of(&mut cx, window.into())
}

fn preview_the_graph(look: &GraphLook) {
    let light = render_graph(ThemeMode::Light, look);
    let dark = render_graph(ThemeMode::Dark, look);
    write_pictures(look.name, GRAPH, &light, &dark, &output_folder());
}

fn graph_look(name: &'static str) -> GraphLook {
    GraphLook {
        name,
        width: SCREEN_WIDTH,
        graph: Ok(graph()),
        replay: None,
        search: "",
        picked: None,
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn graph_screens() {
    preview_the_graph(&GraphLook {
        picked: Some("Retries"),
        ..graph_look("268-graph")
    });
    preview_the_graph(&GraphLook {
        graph: Ok(first_day()),
        ..graph_look("268-first-day")
    });
    preview_the_graph(&GraphLook {
        width: NARROW,
        picked: Some("Retries"),
        ..graph_look("268-narrow")
    });
    preview_the_graph(&GraphLook {
        replay: Some(week()),
        ..graph_look("268-replay")
    });
    preview_the_graph(&GraphLook {
        replay: Some(json!({"steps": []})),
        ..graph_look("268-nothing-changed")
    });
    preview_the_graph(&GraphLook {
        graph: Err("can't read ~/.tako/learner/concepts.json: line 4"),
        ..graph_look("268-cant-draw")
    });
    let mut nothing = graph();
    nothing["nodes"] = json!([]);
    nothing["links"] = json!([]);
    preview_the_graph(&GraphLook {
        graph: Ok(nothing),
        search: "kafka",
        ..graph_look("268-nothing-fits")
    });
    preview_the_graph(&GraphLook {
        graph: Ok(many_repos()),
        ..graph_look("268-many-repos")
    });
}
