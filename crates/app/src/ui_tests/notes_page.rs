use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use tako_protocol::note::Note;
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;
use tempfile::TempDir;

use super::buttons::press;
use super::{Harness, session};
use crate::shell;

mod list;
mod quit;
mod writing;

const API: &str = "github.com/acme/api";
const WEB: &str = "github.com/acme/web";
const HEAD: &str = "---\nby: you\nrepo: github.com/acme/api\n---\n";
const KEYS: &str = "2026-12-28-keys";
const MERGE: &str = "2026-12-27-merge";
const OAUTH: &str = "2026-12-14-oauth";
const NARROW: f32 = 900.;
const A_PAUSE: Duration = Duration::from_millis(1_100);
const ONE_LOOK: Duration = Duration::from_millis(1_100);

struct Notes {
    harness: Harness,
    folder: PathBuf,
    _home: TempDir,
}

fn note(folder: &Path, id: &str, title: &str, by: &str) -> Value {
    json!({
        "note": id,
        "path": folder.join(format!("{id}.md")),
        "title": title,
        "first_words": "Retries must use the same key.",
        "by": by,
        "name": null,
        "repo": API,
        "code": [],
        "concepts": [],
        "session": null,
        "changed_at": "2026-12-28T10:00:00Z",
        "error": null,
    })
}

fn three_notes(folder: &Path) -> Vec<Value> {
    vec![
        note(folder, KEYS, "Idempotency keys", "you"),
        note(folder, MERGE, "Merge api first", "bot"),
        note(folder, OAUTH, "OAuth refresh, in my words", "you"),
    ]
}

fn listed(notes: &[Value]) -> Value {
    json!({
        "notes": notes,
        "matches": notes.len(),
        "matches_without_filters": notes.len(),
        "total": notes.len(),
    })
}

fn takod_with(notes: &[Value]) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", "/w/api")]);
    takod.set_reply(method::NOTE_LIST, listed(notes));
    takod.set_reply(
        method::NOTE_LIST_FILTERS,
        json!({
            "repos": [{"repo": API, "notes": 2}, {"repo": WEB, "notes": 1}],
            "no_repo": 1,
            "areas": [
                {"area": {"kind": "code", "repo": API, "path": "routes/sync.ts"}, "notes": 2},
                {"area": {"kind": "concept", "name": "OAuth"}, "notes": 1},
            ],
        }),
    );
    if let Some(first) = notes.first() {
        takod.set_reply(method::NOTE_GET, first);
    }
    takod
}

impl Notes {
    fn open(cx: &mut TestAppContext) -> Notes {
        Notes::open_with(three_notes, |_| {}, cx)
    }

    fn open_with(
        notes: impl Fn(&Path) -> Vec<Value>,
        change: impl FnOnce(&FakeTakod),
        cx: &mut TestAppContext,
    ) -> Notes {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().canonicalize().unwrap().join("notes");
        fs::create_dir(&folder).unwrap();
        for id in [KEYS, MERGE, OAUTH] {
            fs::write(
                folder.join(format!("{id}.md")),
                format!("{HEAD}Text of {id}\n"),
            )
            .unwrap();
        }
        let takod = takod_with(&notes(&folder));
        change(&takod);
        let harness = Harness::start_with(cx, takod, true);
        harness.click("page-notes", cx);
        Notes {
            harness,
            folder,
            _home: home,
        }
    }

    fn path(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{id}.md"))
    }

    fn on_disk(&self, id: &str) -> String {
        fs::read_to_string(self.path(id)).unwrap()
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

    fn write_at_the_end(&self, text: &str, cx: &mut TestAppContext) {
        self.click("note-text", cx);
        assert!(self.shows("note-editor", cx));
        self.press("cmd-down", cx);
        self.type_text(text, cx);
    }

    fn after(&self, time: Duration, cx: &mut TestAppContext) {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    fn resize_to(&self, width: f32, cx: &mut TestAppContext) {
        let window = self.harness.window(cx).into();
        VisualTestContext::from_window(window, cx).simulate_resize(size(px(width), px(780.)));
        cx.run_until_parked();
    }

    fn right_click(&self, selector: &'static str, cx: &mut TestAppContext) {
        let mut window = VisualTestContext::from_window(self.harness.window(cx).into(), cx);
        let place = window.debug_bounds(selector).unwrap().center();
        window.simulate_mouse_down(place, MouseButton::Right, Modifiers::default());
        window.simulate_mouse_up(place, MouseButton::Right, Modifiers::default());
        cx.run_until_parked();
    }

    fn sent(&self, method: &str) -> Vec<Value> {
        self.harness.takod.sent(method)
    }

    fn asked_for(&self, words: &str, method: &str) {
        let sent = self.sent(method);
        assert!(
            sent.iter().any(|params| params["query"] == words),
            "{sent:?}"
        );
    }

    fn last(&self, method: &str) -> Value {
        self.sent(method).pop().unwrap()
    }

    fn shown_note(&self, cx: &mut TestAppContext) -> Option<String> {
        let window = self.harness.window(cx);
        window
            .read_with(cx, |workspace, cx| {
                let page = workspace.notes_page().read(cx);
                let id = page.note()?.read(cx).id()?;
                Some(id.0.clone())
            })
            .unwrap()
    }

    fn text(&self, cx: &mut TestAppContext) -> String {
        let window = self.harness.window(cx);
        window
            .read_with(cx, |workspace, cx| {
                let page = workspace.notes_page().read(cx);
                page.note().unwrap().read(cx).text_now(cx)
            })
            .unwrap()
    }

    fn lock_the_folder(&self, is_locked: bool) {
        use std::os::unix::fs::PermissionsExt;
        let mode = if is_locked { 0o500 } else { 0o700 };
        fs::set_permissions(&self.folder, fs::Permissions::from_mode(mode)).unwrap();
    }
}

impl Drop for Notes {
    fn drop(&mut self) {
        self.lock_the_folder(false);
    }
}

fn is_a_note(value: &Value) -> Note {
    serde_json::from_value(value.clone()).unwrap()
}
