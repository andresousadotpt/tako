use std::time::Duration;

use gpui::{Keystroke, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, Point, point};
use tako_protocol::code;
use tempfile::TempDir;

use super::*;
use crate::pages::Page;

const PAGE: &str = "notes/19-notes.png";
const NONE: &str = "notes/248-no-notes.png";
const NO_RESULTS: &str = "notes/249-no-results.png";
const NARROW_LIST: &str = "notes/250-narrow-list.png";
const NARROW_NOTE: &str = "notes/251-narrow-note.png";
const WRITE: &str = "notes/265-write-a-note.png";
const ERRORS: &str = "notes/266-delete-and-errors.png";
const NARROW: f32 = 900.;
const API: &str = "github.com/acme/api";
const SYNC: &str = "github.com/acme/sync-service";
const WEB: &str = "github.com/acme/web";
const KEYS: &str = "2026-12-28-idempotency-keys";
const TEXT: &str = "# Idempotency keys

A retry sends the same write again. The server needs a way to see it's a repeat, so it saves it only once.

## Rules

- Every write gets a key, made once on the client.
- A retry reuses the key. Never make a new one.
- The server keeps keys for 24 hours.

```
const key = crypto.randomUUID()
await withRetry(() => push(batch, { key }))
```

## Open question

What happens when two devices send the same key? See [services/merge.ts](https://example.com/merge).
";

const A_LINE_OF_TEXT: (f32, f32) = (760., 340.);
const REPO_CHIP: (f32, f32) = (517., 168.);
const AREA_CHIP: (f32, f32) = (581., 168.);
const SECOND_ROW: (f32, f32) = (420., 316.);
const NEW_NOTE: (f32, f32) = (1340., 40.);
const ADD_A_LINK: (f32, f32) = (1366., 124.);

#[derive(Clone, Copy)]
enum Step {
    Click((f32, f32)),
    RightClick((f32, f32)),
    Keys(&'static str),
    Type(&'static str),
    Wait,
    Changes(fn(&Path)),
}

struct Look {
    name: &'static str,
    mockup: &'static str,
    width: f32,
    prepare: fn(&FakeTakod, &Path),
    steps: Vec<Step>,
}

fn ago(days: i64) -> String {
    let ago = jiff::Timestamp::now() - jiff::Span::new().hours(days * 24);
    ago.to_string()
}

fn row(folder: &Path, id: &str, title: &str, words: &str, days: i64) -> Value {
    json!({
        "note": id, "path": folder.join(format!("{id}.md")), "title": title,
        "first_words": words, "by": "you", "name": null, "repo": null, "code": [],
        "concepts": [], "session": null, "changed_at": ago(days), "error": null,
    })
}

fn with(mut row: Value, fields: Value) -> Value {
    for (name, value) in fields.as_object().expect("fields") {
        row[name] = value.clone();
    }
    row
}

fn notes(folder: &Path) -> Vec<Value> {
    let row = |id: &str, title: &str, words: &str, days: i64, fields: Value| {
        with(self::row(folder, id, title, words, days), fields)
    };
    vec![
        row(
            KEYS,
            "Idempotency keys",
            "Retries must use the same key, or the server can't spot a repeat.",
            0,
            json!({"repo": API, "code": ["routes/sync.ts"]}),
        ),
        row(
            "tz",
            "The tz string has seconds on one path",
            "Check time.ts first next time.",
            0,
            json!({"repo": SYNC, "code": ["sync/time.ts"]}),
        ),
        row(
            "merge",
            "Merge api first",
            "web #431 waits on api #212. Merge api first.",
            1,
            json!({"by": "bot", "name": "PR watcher", "repo": WEB}),
        ),
        row(
            "practice",
            "Practice merge.ts",
            "You read merge.ts twice this week. It may be worth a practice item.",
            4,
            json!({"by": "tako", "repo": API, "code": ["services/merge.ts"]}),
        ),
        row(
            "retro",
            "Retro: why the cache was cold",
            "The cache key included the locale. I guessed right.",
            4,
            json!({"session": SAMPLE_SESSION}),
        ),
        row(
            "oauth",
            "OAuth refresh, in my words",
            "The refresh token lives longer. The access token goes away after an hour.",
            14,
            json!({"concepts": ["OAuth"]}),
        ),
        row(
            "deploys",
            "Staging deploys freeze on Fridays",
            "From the ops email, kept by you.",
            21,
            json!({"by": "bot", "name": "Inbox triage"}),
        ),
    ]
}

fn list_of(notes: &[Value], total: u32) -> Value {
    json!({
        "notes": notes, "matches": notes.len(), "matches_without_filters": notes.len(),
        "total": total,
    })
}

fn usual(takod: &FakeTakod, folder: &Path) {
    let notes = notes(folder);
    takod.set_reply(method::NOTE_LIST, list_of(&notes, 1284));
    takod.set_reply(method::NOTE_GET, &notes[0]);
    takod.set_reply(
        method::NOTE_LIST_FILTERS,
        json!({
            "repos": [
                {"repo": API, "notes": 312}, {"repo": SYNC, "notes": 96},
                {"repo": WEB, "notes": 41},
            ],
            "no_repo": 835,
            "areas": [
                {"area": {"kind": "concept", "name": "OAuth"}, "notes": 12},
                {"area": {"kind": "code", "repo": API, "path": "routes/"}, "notes": 31},
                {"area": {"kind": "code", "repo": API, "path": "routes/sync.ts"}, "notes": 8},
            ],
        }),
    );
    takod.set_reply(
        method::NOTE_FIND_LINKS,
        json!({
            "repos": [API, SYNC, WEB], "concepts": ["sync conflicts"],
            "code": [
                {"kind": "file", "path": "routes/sync.ts"},
                {"kind": "folder", "path": "routes/sync/"},
            ],
        }),
    );
}

fn no_notes(takod: &FakeTakod, _: &Path) {
    takod.set_reply(method::NOTE_LIST, list_of(&[], 0));
}

fn nothing_matches(takod: &FakeTakod, folder: &Path) {
    usual(takod, folder);
    takod.set_reply(method::NOTE_LIST, list_of(&[], 1284));
}

fn deletes(takod: &FakeTakod, folder: &Path) {
    usual(takod, folder);
    takod.set_reply(
        method::NOTE_DELETE,
        json!({"deleted": ".trash/2026-12-29/tz"}),
    );
}

fn cant_delete(takod: &FakeTakod, folder: &Path) {
    usual(takod, folder);
    fail(takod, method::NOTE_DELETE, "the file changed");
}

fn cant_list(takod: &FakeTakod, _: &Path) {
    let why = "can't read ~/.tako/notes: Permission denied";
    fail(takod, method::NOTE_LIST, why);
}

fn fail(takod: &FakeTakod, method: &'static str, why: &str) {
    takod.fail_with(method, RpcError::new(code::INTERNAL_ERROR, why));
}

fn still_indexes(takod: &FakeTakod, folder: &Path) {
    usual(takod, folder);
    takod.set_reply(method::NOTE_LIST, list_of(&notes(folder)[..1], 240));
    takod.set_reply(
        method::INDEX_STATUS,
        json!({"rebuilding": true, "roots": []}),
    );
}

fn broken_ones(takod: &FakeTakod, folder: &Path) {
    usual(takod, folder);
    let path = folder.join(format!("{KEYS}.md"));
    let text = "---\nby: you\nrepo: [api\n---\n# Idempotency keys\n";
    fs::write(&path, text).expect("a broken note");
    let big = folder.join("export.md");
    fs::write(&big, "a".repeat(4_000_000)).expect("a big note");
    let error = |path: &Path, line: Option<u32>, message: &str| {
        let column = line.map(|_| 5);
        json!({"error": {"path": path, "line": line, "column": column, "message": message}})
    };
    let notes = notes(folder);
    let first = with(notes[0].clone(), error(&path, Some(3), "expected `]`"));
    let row = row(folder, "export", "export.md", "", 1);
    let big = with(row, error(&big, None, "The file is over 1 MiB."));
    takod.set_reply(method::NOTE_LIST, list_of(&[first, big], 1284));
}

fn changes_on_disk(folder: &Path) {
    let theirs = TEXT.replace("24 hours", "24 days");
    fs::write(folder.join(format!("{KEYS}.md")), theirs).expect("a changed note");
}

fn is_deleted_on_disk(folder: &Path) {
    fs::remove_file(folder.join(format!("{KEYS}.md"))).expect("a deleted note");
}

fn cant_be_written(folder: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let read_only = fs::Permissions::from_mode(0o500);
    fs::set_permissions(folder, read_only).expect("a locked folder");
}

fn send(input: PlatformInput, window: WindowHandle<Workspace>, cx: &mut HeadlessAppContext) {
    cx.update_window(window.into(), |_, window, cx| {
        window.dispatch_event(input, cx);
    })
    .expect("can't send an event");
    cx.run_until_parked();
    picture_of(cx, window.into());
}

fn click(
    (x, y): (f32, f32),
    button: MouseButton,
    window: WindowHandle<Workspace>,
    cx: &mut HeadlessAppContext,
) {
    let position: Point<gpui::Pixels> = point(px(x), px(y));
    let down = PlatformInput::MouseDown(MouseDownEvent {
        button,
        position,
        click_count: 1,
        ..MouseDownEvent::default()
    });
    send(down, window, cx);
    let up = PlatformInput::MouseUp(MouseUpEvent {
        button,
        position,
        click_count: 1,
        ..MouseUpEvent::default()
    });
    send(up, window, cx);
}

fn press(key: Keystroke, window: WindowHandle<Workspace>, cx: &mut HeadlessAppContext) {
    cx.update_window(window.into(), |_, window, cx| {
        window.dispatch_keystroke(key, cx);
    })
    .expect("can't press a key");
    cx.run_until_parked();
}

fn take(step: Step, folder: &Path, window: WindowHandle<Workspace>, cx: &mut HeadlessAppContext) {
    match step {
        Step::Click(place) => click(place, MouseButton::Left, window, cx),
        Step::RightClick(place) => click(place, MouseButton::Right, window, cx),
        Step::Keys(keys) => keys
            .split(' ')
            .for_each(|key| press(Keystroke::parse(key).expect("a key"), window, cx)),
        Step::Type(text) => text.chars().for_each(|letter| {
            let letter = letter.to_string();
            let key = Keystroke {
                key: letter.clone(),
                key_char: Some(letter),
                ..Keystroke::default()
            };
            press(key, window, cx);
        }),
        Step::Wait => {
            cx.advance_clock(Duration::from_millis(1_100));
            cx.run_until_parked();
        }
        Step::Changes(change) => change(folder),
    }
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let home = TempDir::new().expect("a folder");
    let folder = home.path().canonicalize().expect("a folder").join("notes");
    fs::create_dir(&folder).expect("a folder of notes");
    fs::write(folder.join(format!("{KEYS}.md")), TEXT).expect("a note");
    for id in ["tz", "merge", "practice", "retro", "oauth", "deploys"] {
        fs::write(folder.join(format!("{id}.md")), "Text\n").expect("a note");
    }
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    (look.prepare)(&takod, &folder);
    let connector = Arc::new(FakeConnector::new(takod, true));
    let window = open_workspace_of(look.width, SCREEN_HEIGHT, connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(Selection::Page(Page::Notes), cx);
    });
    picture_of(&mut cx, window.into());
    for step in &look.steps {
        take(*step, &folder, window, &mut cx);
    }
    picture_of(&mut cx, window.into())
}

fn preview(look: &Look) {
    let light = render_look(ThemeMode::Light, look);
    let dark = render_look(ThemeMode::Dark, look);
    write_pictures(look.name, look.mockup, &light, &dark, &output_folder());
}

fn look(name: &'static str, mockup: &'static str, steps: &[Step]) -> Look {
    Look {
        name,
        mockup,
        width: SCREEN_WIDTH,
        prepare: usual,
        steps: steps.to_vec(),
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn notes_page_screens() {
    preview(&look("19-notes", PAGE, &[]));
    preview(&Look {
        prepare: no_notes,
        ..look("248-no-notes", NONE, &[])
    });
    let search = [Step::Click((480., 130.)), Step::Type("kafka")];
    preview(&Look {
        prepare: nothing_matches,
        ..look("249-no-results", NO_RESULTS, &search)
    });
    preview(&Look {
        width: NARROW,
        ..look("250-narrow-list", NARROW_LIST, &[])
    });
    preview(&Look {
        width: NARROW,
        ..look("251-narrow-note", NARROW_NOTE, &[Step::Click((420., 230.))])
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn write_a_note_screens() {
    let write = Step::Click(A_LINE_OF_TEXT);
    let sync = [Step::Click(ADD_A_LINK), Step::Type("sync")];
    let new = [Step::Click(NEW_NOTE), Step::Click(ADD_A_LINK)];
    preview(&look("265-writing", WRITE, &[write]));
    preview(&look("265-new-note", WRITE, &[Step::Click(NEW_NOTE)]));
    preview(&look("265-link", WRITE, &sync));
    preview(&look("265-link-a-new-note", WRITE, &new));
    preview(&look("265-repo", WRITE, &[Step::Click(REPO_CHIP)]));
    preview(&look("265-area", WRITE, &[Step::Click(AREA_CHIP)]));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn note_error_screens() {
    let menu = Step::RightClick(SECOND_ROW);
    let delete = Step::Keys("backspace");
    let pick = Step::Click(SECOND_ROW);
    let mine = [Step::Click(A_LINE_OF_TEXT), Step::Type("mine")];
    let changed = [mine[0], mine[1], Step::Changes(changes_on_disk), Step::Wait];
    let compared = [
        changed[0],
        changed[1],
        changed[2],
        changed[3],
        Step::Click((1370., 170.)),
    ];
    let gone = [Step::Changes(is_deleted_on_disk), Step::Wait];
    let locked = [mine[0], mine[1], Step::Changes(cant_be_written), Step::Wait];
    preview(&look("266-row-menu", ERRORS, &[menu]));
    preview(&look("266-changed-on-disk", ERRORS, &changed));
    preview(&look("266-compare", ERRORS, &compared));
    preview(&look("266-deleted-on-disk", ERRORS, &gone));
    preview(&look("266-not-saved", ERRORS, &locked));
    preview(&Look {
        prepare: deletes,
        ..look("266-deleted", ERRORS, &[pick, delete])
    });
    preview(&Look {
        prepare: cant_delete,
        ..look("266-cant-change", ERRORS, &[pick, delete])
    });
    preview(&Look {
        prepare: cant_list,
        ..look("266-cant-list", ERRORS, &[])
    });
    preview(&Look {
        prepare: still_indexes,
        ..look("266-indexing", ERRORS, &[])
    });
    preview(&Look {
        prepare: broken_ones,
        ..look("266-broken-fields", ERRORS, &[])
    });
    preview(&Look {
        prepare: broken_ones,
        ..look("266-too-big", ERRORS, &[Step::Click((420., 300.))])
    });
}

fn render_save_this(mode: ThemeMode, has_an_answer: bool) -> Picture {
    let mut cx = headless_app();
    let takod = takod_with_an_idle_session();
    takod.set_settings_file(appearance_setting(mode));
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION, "folders": [sample_folder("sync-service")], "repos": [],
            "mode": "ask", "model": null,
            "arms": [sample_arm("writer-1", "claude-code", false)],
        }),
    );
    let answer = "The key stays the same for every retry, so the server saves it once.";
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": [{
            "sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": answer},
        }]}),
    );
    if has_an_answer {
        let saved = row(Path::new("/Users/example/.tako/notes"), "a", "A", "", 0);
        takod.set_reply(method::NOTE_SAVE_ANSWER, saved);
    } else {
        let error = RpcError::new(code::INVALID_REQUEST, "There's no answer to save yet.");
        takod.fail_with(method::NOTE_SAVE_ANSWER, error);
    }
    let connector = Arc::new(FakeConnector::new(takod, true));
    let window = open_workspace(connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(
            Selection::Session(SessionId(SAMPLE_SESSION.to_string())),
            cx,
        );
    });
    picture_of(&mut cx, window.into());
    change_workspace(window, &mut cx, |workspace, window, cx| {
        let view = workspace.session_view().clone();
        view.update(cx, |view, cx| view.say("save this", window, cx));
    });
    picture_of(&mut cx, window.into())
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn save_this_screens() {
    for (name, has_an_answer) in [("266-save-this", true), ("266-no-answer", false)] {
        let light = render_save_this(ThemeMode::Light, has_an_answer);
        let dark = render_save_this(ThemeMode::Dark, has_an_answer);
        write_pictures(name, ERRORS, &light, &dark, &output_folder());
    }
}
