use std::sync::Arc;

use gpui::{Modifiers, TestAppContext, VisualTestContext, point, px, size};
use serde_json::{Value, json};
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;

use super::buttons::press;
use super::{Harness, session};
use crate::workspace::Selection;

mod graph;
mod repo_map;
mod tour;

const API: &str = "github.com/acme/api";
const WEB: &str = "github.com/acme/web";
const API_FOLDER: &str = "/Users/example/api";
const NARROW: f32 = 900.;

struct BrainMap {
    harness: Harness,
}

fn area(path: &str, level: u8) -> Value {
    json!({
        "path": path, "files": 9, "lines": 640, "level": level,
        "you_wrote_most": false, "you_opened_one": level > 0, "black_boxes": 0,
        "is_high_stakes": path == "src/auth/",
        "last_change": {"at": "2026-12-28T10:00:00Z", "by_arm": "Writer", "by_you": false},
    })
}

fn a_map() -> Value {
    let areas = [area("src/auth/", 0), area("src/net.ts", 4)];
    json!({
        "counted": {"kind": "counted"}, "known_percent": 58, "unread_percent": 31,
        "cant_save": null, "boxes": areas, "smaller_boxes": 0, "smaller_lines": 0,
        "rows": areas, "files_and_folders": 214,
    })
}

fn a_graph() -> Value {
    json!({
        "repos": 128, "worked_on": 3, "known_percent": 40, "concepts": 2,
        "open": [API], "other_repos": [], "more_repos": 125,
        "nodes": [
            {"kind": "code", "repo": API, "path": "src/net.ts", "level": 4},
            {"kind": "code", "repo": API, "path": "src/fetch.ts", "level": 0},
            {"kind": "concept", "name": "Retries", "level": 4},
            {"kind": "concept", "name": "Caching", "level": 1},
            {"kind": "closed_repo", "repo": WEB, "known_percent": 22, "areas": 31},
        ],
        "links": [
            {"from": 2, "to": 0, "kind": "tag"},
            {"from": 2, "to": 1, "kind": "bridge", "known_in": API},
            {"from": 0, "to": 1, "kind": "import"},
        ],
        "shown": {"changed_this_week": 12, "you_know": 31, "with_your_notes": 96},
    })
}

fn what_you_know() -> Value {
    json!({
        "level": 4, "is_known": true, "check_is_due": false,
        "last_proven": "2026-12-28T10:00:00Z",
        "skill_dial": "small", "abilities": [], "weakest": "understanding", "calibration": [],
        "tasks_you_took_part_in": {"tasks": 0, "percent": null}, "black_boxes": 0, "debts": 0,
        "practice_items": 2, "about": "Try again when a call fails.",
        "shows_up": [
            {"repo": API, "path": "src/net.ts", "level": 4},
            {"repo": API, "path": "src/fetch.ts", "level": 0},
        ],
    })
}

fn takod() -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    let listed = json!([
        {"repo": API, "folders": [API_FOLDER]},
        {"repo": WEB, "folders": ["/Users/example/web"]},
    ]);
    takod.set_reply(method::REPO_LIST, json!({"repos": listed}));
    let repos = json!([
        {"repo": API, "this_month": true, "known_percent": 58},
        {"repo": WEB, "this_month": true, "known_percent": 22},
    ]);
    takod.set_reply(method::LEARNER_REPOS, json!({"repos": repos}));
    takod.set_reply(method::LEARNER_GRAPH, a_graph());
    takod.set_reply(method::LEARNER_MAP, a_map());
    takod.set_reply(method::LEARNER_AREA, what_you_know());
    takod
}

impl BrainMap {
    fn open(cx: &mut TestAppContext) -> BrainMap {
        BrainMap::open_with(|_| {}, cx)
    }

    fn open_with(change: impl FnOnce(&FakeTakod), cx: &mut TestAppContext) -> BrainMap {
        let takod = takod();
        change(&takod);
        let harness = Harness::start_with(cx, takod, true);
        harness.click("page-brain-map", cx);
        BrainMap { harness }
    }

    fn open_the_repo_map(cx: &mut TestAppContext) -> BrainMap {
        let page = BrainMap::open(cx);
        page.click("view-repo-map", cx);
        page
    }

    fn shows(&self, selector: &'static str, cx: &mut TestAppContext) -> bool {
        self.harness.is_on_screen(selector, cx)
    }

    fn click(&self, selector: &'static str, cx: &mut TestAppContext) {
        self.harness.click(selector, cx);
    }

    fn press(&self, keys: &'static str, cx: &mut TestAppContext) {
        press(&self.harness, keys, cx);
    }

    fn type_text(&self, text: &str, cx: &mut TestAppContext) {
        let window = self.harness.window(cx);
        cx.simulate_input(window.into(), text);
        cx.run_until_parked();
    }

    fn last_sent(&self, method: &str) -> Value {
        self.harness.takod.sent(method).pop().expect("a call")
    }

    fn asked_with(&self, method: &str, field: &str, value: &str) -> bool {
        let mut sent = self.harness.takod.sent(method).into_iter();
        sent.any(|sent| sent[field] == value)
    }

    fn resize_to(&self, width: f32, cx: &mut TestAppContext) {
        let window = self.harness.window(cx).into();
        VisualTestContext::from_window(window, cx).simulate_resize(size(px(width), px(780.)));
        cx.run_until_parked();
    }

    fn left_of(&self, selector: &'static str, cx: &mut TestAppContext) -> f32 {
        let mut window = VisualTestContext::from_window(self.harness.window(cx).into(), cx);
        let bounds = window.debug_bounds(selector).expect("on screen");
        f32::from(bounds.left())
    }

    fn new_session_text(&self, cx: &mut TestAppContext) -> String {
        assert_eq!(self.harness.selection(cx), Selection::Home);
        let window = self.harness.window(cx);
        window
            .read_with(cx, |workspace, cx| {
                workspace.new_session_view().read(cx).typed(cx)
            })
            .unwrap()
    }
}
