use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::thread;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, point,
};
use gpui_component::input::{Position, Replace};
use tempfile::TempDir;

use crate::editor::file_store::{CantSave, WhyNot};
use crate::editor::question::Leaving;
use crate::editor::view::OpenInEditor;

use super::*;

mod calls;
mod colors;
mod completion;
mod edits;
mod ghost_prediction;
mod hints;
mod language_server;
mod problems;
mod renames;
mod signature;
mod symbols;

const NET: &str = "lib/net.ts";
const TIME: &str = "lib/time.ts";
const NET_TEXT: &str = r#"// Tries a call again when it fails. Waits longer each time.
import { sleep } from "./time"

const MAX_DELAY = 5_000

export async function withRetry<T>(
  fn: () => Promise<T>,
  tries = 3,
): Promise<T> {
  for (let i = 0; i < tries; i++) {
    try {
      return await fn()
    } catch (err) {
      if (i === tries - 1) throw err
      await sleep(Math.min(200 * 2 ** i, MAX_DELAY)
    }
  }
  throw new Error("unreachable")
}
"#;
const LIBRARY_TEXT: &str = r#"/// <reference lib="es2015.symbol" />

type Settled<T> = T | PromiseLike<T>;

interface PromiseConstructor {
  readonly prototype: Promise<any>;

  // Makes a Promise that settles when every one does.
  all<T>(values: Iterable<T>): Promise<T[]>;
  reject<T = never>(reason?: any): Promise<T>;
}
"#;
const NOTE: &str = "docs/idempotency.md";
const NOTE_TEXT: &str = r#"# Idempotency keys

A retry sends the same write again. The server needs a way to see it's a repeat, so it saves it only once.

## Rules

- Every write gets a key, made **once** on the client.
- A retry reuses the key. *Never* make a new one.
- The server keeps keys for 24 hours, in `sync_keys`.

> Without a key, a retry can save the same write twice.

```ts
const key = crypto.randomUUID()
await withRetry(() => push(batch, { key }))
```

More in [the retry guide](https://example.com/retry-guide).
"#;
const BANNER: &str = "src/components/SyncBanner.tsx";
const CHANGES: &str = "fixtures/changes.json";
const CHANGES_SIZE: usize = 4_404_019;
const ICON: &str = "public/icon.png";
const ICON_SIZE: usize = 48 * 1024;
const LIBRARY: &str = "typescript/lib/lib.es2015.promise.d.ts";
const SHELL_PROMPT: &str = "\u{1b}[1;36msync-service\u{1b}[0m \u{1b}[35mtako/retry\u{1b}[0m % ";
const LONGEST_WAIT: Duration = Duration::from_secs(5);
const LAST_TYPED: Position = Position {
    line: 14,
    character: 51,
};

struct Files {
    root: PathBuf,
    _temporary: TempDir,
}

impl Files {
    fn sample() -> Files {
        let temporary = tempfile::tempdir().expect("can't make a temp folder");
        let root = temporary.path().canonicalize();
        let files = Files {
            root: root.expect("can't find the temp folder"),
            _temporary: temporary,
        };
        files.write("sync-service", NET, NET_TEXT.as_bytes());
        files.write("sync-service", NOTE, NOTE_TEXT.as_bytes());
        files.write("web", BANNER, b"export function SyncBanner() {}\n");
        files.write("web", ICON, &[0; ICON_SIZE]);
        files.write("sync-service", CHANGES, changes().as_bytes());
        files.write("outside", LIBRARY, LIBRARY_TEXT.as_bytes());
        files
    }

    fn path(&self, repo: &str, file: &str) -> PathBuf {
        self.root.join(repo).join(file)
    }

    fn write(&self, repo: &str, file: &str, text: &[u8]) {
        let path = self.path(repo, file);
        let folder = path.parent().expect("a file has a folder");
        fs::create_dir_all(folder).expect("can't make a sample folder");
        fs::write(path, text).expect("can't write a sample file");
    }

    fn takod(&self) -> Arc<FakeTakod> {
        let takod = sample_takod();
        takod.set_reply(method::SESSION_GET, self.session(true));
        takod
    }

    fn session(&self, writer_is_in_turn: bool) -> Value {
        let arm = |arm: &str, repo: &str, in_turn: bool| {
            let mut sample = sample_arm(arm, "claude-code", in_turn);
            sample["repo"] = json!(format!("github.com/acme/{repo}"));
            sample["worktree"] = json!(self.root.join(repo));
            sample
        };
        json!({
            "session": SAMPLE_SESSION,
            "folders": [sample_folder("sync-service"), sample_folder("web")],
            "repos": [
                {"repo": "github.com/acme/sync-service", "folder": sample_folder("sync-service")},
                {"repo": "github.com/acme/web", "folder": sample_folder("web")},
            ],
            "mode": "ask",
            "model": null,
            "arms": [
                arm("writer", "sync-service", writer_is_in_turn),
                arm("tester", "web", false),
            ],
        })
    }
}

fn changes() -> String {
    let mut text = "{\n  \"cursor\": 1042,\n  \"changes\": [\n".to_string();
    let kinds = [
        ("insert", "notes"),
        ("update", "notes"),
        ("delete", "tags"),
        ("insert", "notes"),
        ("insert", "tags"),
        ("update", "notes"),
        ("insert", "notes"),
    ];
    let mut rows = (1..).zip(kinds.into_iter().cycle());
    while text.len() < CHANGES_SIZE
        && let Some((number, (change, table))) = rows.next()
    {
        text.push_str(&format!(
            "    {{ \"id\": \"c_{number:02}\", \"op\": \"{change}\", \"table\": \"{table}\" }},\n"
        ));
    }
    text.truncate(CHANGES_SIZE);
    text
}

struct Preview {
    cx: HeadlessAppContext,
    window: WindowHandle<Workspace>,
    takod: Arc<FakeTakod>,
    connector: Arc<FakeConnector>,
    files: Files,
}

impl Preview {
    fn start(mode: ThemeMode, (width, height): (f32, f32)) -> Preview {
        Preview::start_with(appearance_setting(mode), (width, height))
    }

    fn start_with(
        settings: serde_json::Map<String, Value>,
        (width, height): (f32, f32),
    ) -> Preview {
        let files = Files::sample();
        let takod = files.takod();
        takod.set_settings_file(settings);
        let mut cx = headless_app();
        let connector = FakeConnector::new(Arc::clone(&takod), true);
        connector.set_output("1", SHELL_PROMPT);
        let connector = Arc::new(connector);
        let used: Arc<dyn Connector> = Arc::clone(&connector) as Arc<dyn Connector>;
        cx.update(|cx| shell::set_up(used, Rc::new(|_| {}), cx));
        cx.run_until_parked();
        let window = cx
            .open_window(size(px(width), px(height)), |window, cx| {
                let connection = shell::connection(cx);
                cx.new(|cx| Workspace::new(connection, window, cx))
            })
            .expect("can't open the headless window");
        cx.run_until_parked();
        let mut preview = Preview {
            cx,
            window,
            takod,
            connector,
            files,
        };
        preview.update(|workspace, _, cx| workspace.select(Screen::session().selection, cx));
        preview
    }

    fn update(
        &mut self,
        change: impl FnOnce(&mut Workspace, &mut gpui::Window, &mut gpui::Context<Workspace>),
    ) {
        let window = self.window;
        self.cx
            .update(|cx| window.update(cx, change))
            .expect("the window closed");
        self.cx.run_until_parked();
    }

    fn open(&mut self, repo: &str, file: &str, line: u32) {
        let file = OpenInEditor::at_line(self.files.path(repo, file), line);
        self.update(|workspace, window, cx| {
            workspace
                .session_view()
                .update(cx, |view, cx| view.open_file(file, window, cx))
        });
    }

    fn type_text(&mut self, at: Position, text: &'static str) {
        self.update(|workspace, window, cx| {
            let editor = workspace.session_view().read(cx).editor().read(cx);
            let state = editor.shown_file().expect("no file is open").text.clone();
            state.update(cx, |state, cx| {
                state.set_cursor_position(at, window, cx);
                state.insert(text, window, cx);
            });
        });
    }

    fn open_unsaved_net(&mut self) {
        self.open("sync-service", NET, 1);
        self.type_text(LAST_TYPED, ")");
    }

    fn tool_calls(&mut self, calls: &[Value]) {
        for (number, call) in calls.iter().enumerate() {
            let mut update = json!({
                "sessionUpdate": "tool_call",
                "toolCallId": format!("path-{number}"),
                "status": "completed",
            });
            if let (Some(update), Some(call)) = (update.as_object_mut(), call.as_object()) {
                update.extend(call.clone());
            }
            let update = json!({"arm": "writer", "update": update});
            self.takod.notify_app(method::ARM_UPDATE, Some(update));
        }
        self.cx.run_until_parked();
    }

    fn call(&self, title: &str, file: &str, line: Option<u32>) -> Value {
        let path = self.files.path("sync-service", file);
        json!({"title": title, "locations": [{"path": path, "line": line}]})
    }

    fn calls_with_paths(&mut self) {
        let calls = [
            self.call("Read lib/net.ts", NET, Some(6)),
            self.call("Read lib/time.ts", TIME, None),
            self.call("Edit `lib/net.ts`", NET, Some(15)),
        ];
        self.tool_calls(&calls);
    }

    fn new_terminal_here(&mut self, right_click: (f32, f32)) {
        self.cx.allow_parking();
        self.in_window(|window, _| window.activate_window());
        let (x, y) = right_click;
        let (right, down) = FROM_THE_RIGHT_CLICK_TO_THE_ROW;
        self.right_click(x, y);
        self.click((x + right, y + down));
    }

    fn wait_for_the_shell(&mut self) {
        let started = Instant::now();
        let mut before = self.picture();
        loop {
            thread::sleep(Duration::from_millis(100));
            self.cx.run_until_parked();
            let now = self.picture();
            if now.pixels == before.pixels {
                return;
            }
            assert!(started.elapsed() < LONGEST_WAIT, "the shell never settles");
            before = now;
        }
    }

    fn a_second_later(&mut self) {
        self.cx.advance_clock(Duration::from_secs(1));
        self.cx.run_until_parked();
    }

    fn arm_edits_net(&mut self) {
        let update = json!({
            "arm": "writer",
            "update": {
                "sessionUpdate": "tool_call",
                "toolCallId": "edit-net",
                "title": "Edit lib/net.ts",
                "kind": "edit",
                "status": "completed",
                "locations": [{"path": self.files.path("sync-service", NET)}],
            },
        });
        self.takod.notify_app(method::ARM_UPDATE, Some(update));
        self.cx.run_until_parked();
    }

    fn expand(&mut self) {
        self.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.toggle_expand(cx));
        });
    }

    fn compare(&mut self) {
        self.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.compare(cx));
        });
    }

    fn point_at(&mut self, x: f32, y: f32) {
        self.picture();
        self.send(PlatformInput::MouseMove(MouseMoveEvent {
            position: point(px(x), px(y)),
            ..MouseMoveEvent::default()
        }));
        self.a_second_later();
    }

    fn press(&mut self, key: &'static str) {
        self.send_key(Keystroke::parse(key).expect("no such key"));
    }

    fn send_key(&mut self, key: Keystroke) {
        self.in_window(|window, cx| {
            window.dispatch_keystroke(key, cx);
        });
    }

    fn search(&mut self, text: &str) {
        self.in_window(|window, _| window.activate_window());
        self.press("cmd-f");
        self.write(text);
    }

    fn match_case(&mut self) {
        self.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().read(cx);
            let state = editor.shown_file().expect("no file is open").text.clone();
            state.update(cx, |state, cx| {
                let query = state.search_session().query.clone();
                state.set_search_query(query, false, cx);
            });
        });
    }

    fn replace_with(&mut self, text: &str) {
        self.in_window(|window, cx| window.dispatch_action(Box::new(Replace), cx));
        self.write(text);
        self.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().read(cx);
            let state = editor.shown_file().expect("no file is open").text.read(cx);
            assert!(state.search_session().replace_mode);
            assert!(!state.value().contains(text), "the file got the text");
        });
    }

    fn write(&mut self, text: &str) {
        for letter in text.chars() {
            self.send_key(Keystroke {
                key: letter.to_string(),
                ..Keystroke::default()
            });
        }
    }

    fn click(&mut self, (x, y): (f32, f32)) {
        self.click_with(MouseButton::Left, x, y);
    }

    fn right_click(&mut self, x: f32, y: f32) {
        self.click_with(MouseButton::Right, x, y);
    }

    fn click_with(&mut self, button: MouseButton, x: f32, y: f32) {
        let position = point(px(x), px(y));
        self.point_at(x, y);
        self.send(PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            click_count: 1,
            ..MouseDownEvent::default()
        }));
        self.send(PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            click_count: 1,
            ..MouseUpEvent::default()
        }));
    }

    fn send(&mut self, event: PlatformInput) {
        self.in_window(|window, cx| {
            window.dispatch_event(event, cx);
        });
    }

    fn in_window(&mut self, run: impl FnOnce(&mut gpui::Window, &mut App)) {
        let window = AnyWindowHandle::from(self.window);
        self.cx
            .update(|cx| window.update(cx, |_, window, cx| run(window, cx)))
            .expect("the window closed");
        self.cx.run_until_parked();
    }

    fn picture(&mut self) -> Picture {
        let image = self
            .cx
            .capture_screenshot(self.window.into())
            .expect("can't render the window");
        Picture {
            width: image.width(),
            height: image.height(),
            pixels: image.into_raw(),
        }
    }
}

fn preview_editor(name: &str, mockup: &str, window: (f32, f32), steps: impl Fn(&mut Preview)) {
    let folder = output_folder();
    let [light, dark] = [ThemeMode::Light, ThemeMode::Dark].map(|mode| {
        let mut preview = Preview::start(mode, window);
        steps(&mut preview);
        preview.picture()
    });
    write_png(&light, &folder.join(format!("{name}-light.png")));
    write_png(&dark, &folder.join(format!("{name}-dark.png")));
    let mockup = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(MOCKUPS)
        .join(format!("{mockup}.png"));
    write_png(
        &side_by_side(&read_png(&mockup), &half_size(&light)),
        &folder.join(format!("{name}-side-by-side.png")),
    );
}

const WINDOW: (f32, f32) = (SCREEN_WIDTH, SCREEN_HEIGHT);
const NARROW: (f32, f32) = (900., 780.);
const FIRST_PATH: (f32, f32) = (390., 214.);
const PATH_IN_THE_OPEN_CALL: (f32, f32) = (340., 234.);
const LAST_ENTRY: usize = 3;
const IN_THE_TEXT: (f32, f32) = (1_020., 200.);
const IN_THE_NARROW_TEXT: (f32, f32) = (500., 165.);
const FROM_THE_RIGHT_CLICK_TO_DEFINITION: f32 = 113.;
const FROM_THE_RIGHT_CLICK_TO_THE_ROW: (f32, f32) = (60., 681.);
const LIMITS: &str = "editor/76-limits-and-failed-save";

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn editor_screens() {
    let drawn = "ship-a-feature/12-editor";
    preview_editor("12-editor", drawn, WINDOW, Preview::open_unsaved_net);
    preview_editor("75-expanded", "editor/75-expanded", WINDOW, |preview| {
        preview.open_unsaved_net();
        preview.expand();
    });
    let (x, y) = IN_THE_TEXT;
    let (right, down) = FROM_THE_RIGHT_CLICK_TO_THE_ROW;
    let menu = "code-intelligence/142-menu-with-every-action";
    preview_editor("142-menu-outside", menu, WINDOW, |preview| {
        preview.open("outside", LIBRARY, 1);
        preview.right_click(x, y);
        preview.point_at(x + right, y + down);
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn new_terminal_here_screens() {
    let places = [
        ("", WINDOW, IN_THE_TEXT),
        ("-narrow", NARROW, IN_THE_NARROW_TEXT),
    ];
    for (suffix, window, place) in places {
        let question = format!("142-new-terminal-question{suffix}");
        preview_editor(&question, CHANGED, window, |preview| {
            preview.open_unsaved_net();
            preview.new_terminal_here(place);
        });
        let shown = format!("142-new-terminal{suffix}");
        preview_editor(&shown, "terminal/68-terminal", window, |preview| {
            preview.open("sync-service", NET, 1);
            preview.new_terminal_here(place);
            preview.wait_for_the_shell();
        });
    }
}

const CLOSE_BUTTON: (f32, f32) = (1_420., 66.);

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn close_button_screens() {
    let drawn = "editor/112-close-the-editor";
    let point_at_close = |preview: &mut Preview| {
        let (x, y) = CLOSE_BUTTON;
        preview.point_at(x, y);
    };
    preview_editor("112-close", drawn, WINDOW, |preview| {
        preview.open_unsaved_net();
        point_at_close(preview);
    });
    preview_editor("112-close-expanded", drawn, WINDOW, |preview| {
        preview.open_unsaved_net();
        preview.expand();
        point_at_close(preview);
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn editor_limits_screens() {
    preview_editor("76-read-only", LIMITS, WINDOW, |preview| {
        preview.open("outside", LIBRARY, 5)
    });
    preview_editor("76-plain-mode", LIMITS, WINDOW, |preview| {
        preview.open("sync-service", CHANGES, 1)
    });
    preview_editor("76-cant-edit", LIMITS, WINDOW, |preview| {
        preview.open("web", ICON, 1)
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn failed_save_screens() {
    preview_editor("76-permission-denied", LIMITS, WINDOW, |preview| {
        show_failed_save(preview, CantSave::PermissionDenied)
    });
    preview_editor("76-macos-blocks", LIMITS, WINDOW, |preview| {
        show_failed_save(preview, CantSave::BlockedByMacOs)
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn narrow_screens() {
    let editor = "editor/114-narrow-editor";
    let thread = "editor/115-narrow-thread";
    preview_editor(
        "114-narrow-editor",
        editor,
        NARROW,
        Preview::open_unsaved_net,
    );
    preview_editor("115-narrow-thread", thread, NARROW, |preview| {
        preview.open_unsaved_net();
        preview.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.go_behind_the_thread(cx));
        });
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn cant_read_screens() {
    let drawn = "editor/113-cant-read-a-file";
    preview_editor("113-not-there", drawn, WINDOW, |preview| {
        preview.open("sync-service", "lib/backoff.ts", 1)
    });
    preview_editor("113-permission-denied", drawn, WINDOW, |preview| {
        let path = preview.files.path("web", BANNER);
        fs::set_permissions(path, Permissions::from_mode(0o000)).expect("can't lock the sample");
        preview.open("web", BANNER, 1);
    });
    preview_editor("113-macos-blocks", drawn, WINDOW, |preview| {
        preview.open("web", ICON, 1);
        preview.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| {
                editor.fail_the_open(WhyNot::BlockedByMacOs, cx)
            });
        });
    });
    preview_editor("113-folder", drawn, WINDOW, |preview| {
        preview.open("sync-service", "lib", 1)
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn path_screens() {
    let drawn = "editor/116-path-in-the-thread";
    preview_editor("116-paths", drawn, WINDOW, Preview::calls_with_paths);
    preview_editor("116-mouse-on-a-path", drawn, WINDOW, |preview| {
        preview.calls_with_paths();
        preview.point_at(FIRST_PATH.0, FIRST_PATH.1);
    });
    preview_editor("116-open-tool-call", drawn, WINDOW, |preview| {
        let mut call = preview.call("Edit lib/net.ts", NET, Some(15));
        call["content"] = json!([{
            "type": "diff",
            "path": preview.files.path("sync-service", NET),
            "oldText": "await sleep(200)\n",
            "newText": "const wait = 200 * 2 ** i\nawait sleep(wait)\n",
        }]);
        preview.tool_calls(&[call]);
        preview.update(|workspace, _, cx| {
            let view = workspace.session_view().clone();
            view.update(cx, |view, cx| view.toggle_entry(LAST_ENTRY, cx));
        });
        preview.point_at(PATH_IN_THE_OPEN_CALL.0, PATH_IN_THE_OPEN_CALL.1);
    });
    preview_editor("116-outside", drawn, WINDOW, |preview| {
        let library = "/opt/typescript/lib/lib.es2015.promise.d.ts";
        let title = format!("Read {library}");
        let call = json!({"title": title, "locations": [{"path": library, "line": 9}]});
        preview.tool_calls(&[call]);
        preview.point_at(FIRST_PATH.0, FIRST_PATH.1);
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn search_screens() {
    let drawn = "editor/117-search-in-a-file";
    preview_editor("117-matches", drawn, WINDOW, |preview| {
        preview.open("sync-service", NET, 6);
        preview.search("tries");
        preview.press("enter");
    });
    preview_editor("117-no-match", drawn, WINDOW, |preview| {
        preview.open("sync-service", NET, 6);
        preview.search("attempts");
    });
    preview_editor("117-replace", drawn, WINDOW, |preview| {
        preview.open("sync-service", NET, 6);
        preview.search("tries");
        preview.match_case();
        preview.replace_with("attempts");
    });
    preview_editor("117-read-only", drawn, WINDOW, |preview| {
        preview.open("outside", LIBRARY, 5);
        preview.search("promise");
    });
}

fn show_the_note(preview: &mut Preview) {
    preview.open("sync-service", NOTE, 7);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn markdown_screens() {
    let drawn = "editor/124-markdown-file";
    preview_editor("124-markdown", drawn, WINDOW, show_the_note);
    preview_editor("124-markdown-expanded", drawn, WINDOW, |preview| {
        show_the_note(preview);
        preview.expand();
    });
}

fn show_failed_save(preview: &mut Preview, error: CantSave) {
    preview.open_unsaved_net();
    preview.update(|workspace, _, cx| {
        let editor = workspace.session_view().read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.fail_the_save(error, cx));
    });
}

const CHANGED: &str = "editor/77-changed-on-disk";
const DRAWN_CALL: &str = "Math.min(200 * 2 ** i, MAX_DELAY)";
const BEFORE_THE_CHANGE: Position = Position {
    line: 14,
    character: 18,
};

fn change_the_open_file(preview: &mut Preview) {
    let text = |delay: &str| NET_TEXT.replace(DRAWN_CALL, delay);
    preview
        .files
        .write("sync-service", NET, text("i)").as_bytes());
    preview.open("sync-service", NET, 15);
    preview.type_text(BEFORE_THE_CHANGE, "200 * 2 ** ");
    preview
        .files
        .write("sync-service", NET, text("backoff(i))").as_bytes());
    preview.arm_edits_net();
    preview.a_second_later();
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn changed_on_disk_screens() {
    preview_editor("77-changed", CHANGED, WINDOW, change_the_open_file);
    preview_editor("77-compare", CHANGED, WINDOW, |preview| {
        change_the_open_file(preview);
        preview.compare();
    });
    preview_editor("77-deleted", CHANGED, WINDOW, |preview| {
        preview.open_unsaved_net();
        fs::remove_file(preview.files.path("sync-service", NET)).expect("can't delete the sample");
        preview.a_second_later();
    });
    preview_editor("77-changed-narrow", CHANGED, NARROW, change_the_open_file);
    preview_editor("77-lit-lines", CHANGED, WINDOW, |preview| {
        preview.open("sync-service", NET, 1);
        let text = NET_TEXT.replace("tries = 3", "tries = 5");
        preview.files.write("sync-service", NET, text.as_bytes());
        preview.a_second_later();
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn save_question_screens() {
    let drawn = CHANGED;
    preview_editor("77-save-question", drawn, WINDOW, |preview| {
        preview.open_unsaved_net();
        preview.open("web", BANNER, 1);
        preview.type_text(Position::new(0, 0), "// Shows the sync state.\n");
        preview.update(|workspace, window, cx| workspace.leave(Leaving::App, window, cx));
    });
    preview_editor("77-save-one-file", drawn, WINDOW, |preview| {
        preview.open_unsaved_net();
        preview.update(|workspace, window, cx| workspace.leave(Leaving::Editor, window, cx));
    });
}

const THEMES: [(&str, &str, ThemeMode); 7] = [
    ("78-tako-light", "tako", ThemeMode::Light),
    ("78-tako-dark", "tako", ThemeMode::Dark),
    ("79-github-light", "GitHub", ThemeMode::Light),
    ("79-github-dark", "GitHub", ThemeMode::Dark),
    ("79-light-plus", "Light+", ThemeMode::Light),
    ("79-dark-plus", "Dark+", ThemeMode::Dark),
    ("79-catppuccin-mocha", "Catppuccin Mocha", ThemeMode::Dark),
];

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn syntax_theme_screens() {
    let folder = output_folder();
    for (name, theme, mode) in THEMES {
        let mut settings = appearance_setting(mode);
        settings.insert(
            "syntax_theme".to_string(),
            json!({"light": theme, "dark": theme}),
        );
        let mut preview = Preview::start_with(settings, WINDOW);
        preview.open_unsaved_net();
        write_png(&preview.picture(), &folder.join(format!("{name}.png")));
        show_the_note(&mut preview);
        write_png(
            &preview.picture(),
            &folder.join(format!("{name}-markdown.png")),
        );
    }
}
