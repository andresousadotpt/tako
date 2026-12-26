use std::sync::atomic::Ordering;

use gpui::Modifiers;
use tako_protocol::RpcError;
use tako_protocol::language_server::{
    FilePlace, LACKS_YOUR_SHELLS_PATH, LOOKING_FOR_THE_PROGRAM, LineSpan, PlaceKind, TextPlace,
};

use super::*;

const RETRY: &str = "native/src/retry.rs";
const RETRY_TEXT: &str = r#"use std::time::Duration;

const MAX_DELAY: Duration = Duration::from_secs(5);

pub fn backoff(attempt: u32) -> Duration {
    let wait = Duration::from_millis(200) * 2u32.pow(attempt);
    wait.min(MAX_DELAY)
}
"#;
const TIME_TEXT: &str = "export function sleep(ms: number): Promise<void> {\n  return new Promise((done) => setTimeout(done, ms))\n}\n";
const LAST_LINE: u32 = 8;
const REPO_CODE_IN_YOUR_FOLDER: (f32, f32) = (820., 575.);
const IT_RUNS_NOWHERE: (f32, f32) = (820., 522.);
const IT_RUNS_IN_YOUR_FOLDER: (f32, f32) = (820., 566.);
const REPO_CODE_WITH_NO_FILES: (f32, f32) = (820., 742.);
const SAVE: (f32, f32) = (1116., 836.);
const ASK_AN_AGENT: (f32, f32) = (932., 836.);
const START_IN_SCRATCH_FOLDERS: (f32, f32) = (850., 845.);
const ACCEPT_AND_START: (f32, f32) = (782., 809.);
const BESIDE_THE_CARD: (f32, f32) = (1300., 600.);
const STATUS_HEIGHT: u32 = 2 * 56;
const STATES: &str = "editor/91-language-server-states";
const CHOICE: &str = "editor/89-language-server-choice";
const REVIEW: &str = "editor/90-changed-program-file";
const REVIEW_NOT_SAVED: &str = "editor/196-changed-program-file-not-saved";
const REPO_PROGRAM: &str = "editor/183-language-server-repo-program";
const LAST_TEXTS: &str = "editor/217-language-server-last-texts";
const CHOICE_STATES: &str = "editor/190-language-server-choice-states";
const NO_REPO: &str = "editor/209-language-server-no-repo";
const COURSE: &str = "course";
const MAIN: &str = "src/main.rs";
const MAIN_TEXT: &str = "fn main() {\n    println!(\"Hello\");\n}\n";
const NOT_SAVED_YET: &str = "editor/198-answers-not-saved-yet";
const HOVER: &str = "ship-a-feature/12-editor";
const PLACES_STATES: &str = "code-intelligence/141-places-states";
const FIND_USES: &str = "code-intelligence/140-find-uses";
const FIND_USES_NARROW: &str = "code-intelligence/146-find-uses-narrow";
const MENU: &str = "code-intelligence/142-menu-with-every-action";
const POLL: &str = "lib/poll.ts";
const POLL_TEXT: &str = r#"import { sleep } from "./time"

export async function poll(check: () => Promise<boolean>, interval: number) {
  let done = false
  while (!done) {
    await sleep(interval)
    done = await check()
  }
}
"#;
const BACKOFF: &str = "native/src/backoff.rs";
const BACKOFF_TEXT: &str = r#"use std::time::Duration;

pub struct Exponential;

pub trait Backoff {
    fn delay(&self, attempt: u32) -> Duration;
}

pub struct Fixed;

impl Backoff for Exponential {
    fn delay(&self, attempt: u32) -> Duration {
        Duration::from_millis(200) * 2u32.pow(attempt)
    }
}

impl Backoff for Fixed {
    fn delay(&self, _: u32) -> Duration {
        Duration::from_secs(1)
    }
}
"#;
const JOBS: &str = "native/src/jobs.rs";
const JOBS_TEXT: &str = "pub struct JobBackoff;\n\nimpl Backoff for JobBackoff {}\n";
const USES_OF_SLEEP: [(&str, u32, &str); 4] = [
    (NET, 2, "sleep"),
    (NET, 15, "sleep"),
    (POLL, 1, "sleep"),
    (POLL, 6, "sleep"),
];

pub(super) struct Shown {
    language: &'static str,
    state: &'static str,
    reason: Option<&'static str>,
    file: Option<&'static str>,
    install: Option<&'static str>,
    repo_code: bool,
}

pub(super) fn rust(state: &'static str) -> Shown {
    Shown {
        language: "rust",
        state,
        reason: None,
        file: None,
        install: None,
        repo_code: false,
    }
}

pub(super) fn checked_rust() -> Shown {
    Shown {
        repo_code: true,
        ..rust("running")
    }
}

fn off(reason: &'static str) -> Shown {
    Shown {
        reason: Some(reason),
        ..rust("off")
    }
}

pub(super) fn typescript(state: &'static str) -> Shown {
    Shown {
        language: "typescript",
        ..rust(state)
    }
}

fn line(change: &str, text: &str) -> Value {
    json!({"change": change, "text": text})
}

fn program_file(path: &str, diff: Vec<Value>, repo_program: Option<&str>) -> Value {
    let programs: Vec<Value> = repo_program
        .map(|name| json!({"name": name, "is_known": true}))
        .into_iter()
        .collect();
    json!({"path": path, "diff": diff, "problem": null, "repo_programs": programs})
}

fn toolchain(change: &str) -> Value {
    let text = ["[toolchain]", "channel = \"1.92.0\""];
    let lines = text.map(|text| line(change, text)).into();
    program_file("native/rust-toolchain.toml", lines, None)
}

fn config(program: &str, repo_program: Option<&str>) -> Value {
    let wrapper = format!("rustc-wrapper = \"{program}\"");
    let lines = vec![line("added", "[build]"), line("added", &wrapper)];
    program_file("native/.cargo/config.toml", lines, repo_program)
}

fn choices(language: &str, files: &[Value]) -> Value {
    json!({
        "language": language,
        "has_repo": true,
        "run_in": null,
        "repo_code": null,
        "digest": "one",
        "program_files": files,
    })
}

impl Preview {
    fn server(&self, shown: &Shown) -> Value {
        json!({
            "worktree": self.files.root.join("sync-service"),
            "language": shown.language,
            "program": shown.language,
            "state": shown.state,
            "reason": shown.reason,
            "file": shown.file,
            "install": shown.install,
            "repo_code": shown.repo_code,
        })
    }

    pub(super) fn open_with(&mut self, file: &str, line: u32, shown: &Shown) {
        self.files
            .write("sync-service", RETRY, RETRY_TEXT.as_bytes());
        self.files.write("sync-service", TIME, TIME_TEXT.as_bytes());
        self.open_text(file, line, shown);
    }

    pub(super) fn open_text(&mut self, file: &str, line: u32, shown: &Shown) {
        let server = self.server(shown);
        self.takod.set_reply(method::LANGUAGE_SERVER_OPEN, server);
        self.open("sync-service", file, line);
    }

    fn open_retry(&mut self, line: u32, shown: &Shown) {
        self.open_with(RETRY, line, shown);
    }

    fn server_is(&mut self, shown: &Shown) {
        let server = self.server(shown);
        self.takod
            .notify_app(method::LANGUAGE_SERVER_CHANGED, Some(server));
        self.cx.run_until_parked();
    }

    fn arm_edits(&mut self, file: &str) {
        let update = json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "edit-program-file",
            "title": format!("Edit {file}"),
            "kind": "edit",
            "status": "completed",
            "locations": [{"path": self.files.path("sync-service", file)}],
        });
        let update = json!({"arm": "writer", "update": update});
        self.takod.notify_app(method::ARM_UPDATE, Some(update));
        self.cx.run_until_parked();
    }

    fn offers(&mut self, choices: Value) {
        self.takod
            .set_reply(method::LANGUAGE_SERVER_CHOICES, choices);
    }

    fn cant_save_with(&mut self, button: (f32, f32)) {
        self.takod.fail_with(
            method::LANGUAGE_SERVER_CHOOSE,
            RpcError::internal("No space left on device"),
        );
        self.click(button);
        self.point_at(BESIDE_THE_CARD.0, BESIDE_THE_CARD.1);
    }

    fn press_status_button(&mut self) {
        self.update(|workspace, window, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.press_status_button(window, cx));
        });
    }

    fn mouse_on(&mut self, text: &str, modifiers: Modifiers) {
        self.in_window(|window, _| window.activate_window());
        self.picture();
        let mut place = None;
        self.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().read(cx);
            let state = editor.shown_file().expect("no file is open").text.read(cx);
            let start = state.text().to_string().find(text).expect("no such text");
            place = state.range_to_bounds(&(start..start + text.len()));
        });
        let position = place.expect("the text isn't on the screen").center();
        self.send(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            modifiers,
            ..MouseMoveEvent::default()
        }));
        self.a_second_later();
    }

    pub(super) fn found_problems(&mut self, file: &str, problems: Value) {
        let found = json!({
            "path": self.files.path("sync-service", file),
            "version": 1,
            "problems": problems,
        });
        self.takod
            .notify_app(method::LANGUAGE_SERVER_PROBLEMS, Some(found));
        self.cx.run_until_parked();
    }

    fn knows_sleep(&mut self) {
        let about = "```typescript\nfunction sleep(ms: number): Promise<void>\n```";
        let hover = json!({"version": 1, "text": about});
        self.takod.set_reply(method::LANGUAGE_SERVER_HOVER, hover);
        self.files.write("sync-service", TIME, TIME_TEXT.as_bytes());
        self.finds(PlaceKind::Definition, &[(TIME, 1, "sleep")]);
        self.files.write("sync-service", POLL, POLL_TEXT.as_bytes());
        self.finds(PlaceKind::Uses, &USES_OF_SLEEP);
    }

    fn finds(&self, kind: PlaceKind, places: &[(&str, u32, &str)]) {
        let places = places.iter().map(|(file, line, name)| {
            let path = self.files.path("sync-service", file);
            let text = fs::read_to_string(&path).expect("no such sample file");
            let line = line - 1;
            let text = text.lines().nth(line as usize).expect("no such line");
            let column = text.find(name).expect("the name isn't in its line");
            let shown = text.trim_start();
            let start = column - (text.len() - shown.len());
            FilePlace {
                path,
                at: TextPlace {
                    line,
                    column: column as u32,
                },
                text: shown.to_string(),
                name: LineSpan {
                    start: start as u32,
                    end: (start + name.len()) as u32,
                },
            }
        });
        self.takod.set_places(kind, places.collect());
    }

    fn press_on(
        &mut self,
        file: &str,
        (line, name): (u32, &str),
        keys: &'static str,
        shown: &Shown,
    ) {
        self.open_with(file, line, shown);
        let mut place = None;
        self.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().read(cx);
            let state = editor.shown_file().expect("no file is open").text.read(cx);
            let text = state.text().to_string();
            let text = text.lines().nth(line as usize - 1).expect("no such line");
            place = text.find(name);
        });
        let at = Position::new(line - 1, place.expect("no such name") as u32);
        self.update(|workspace, window, cx| {
            let editor = workspace.session_view().read(cx).editor().read(cx);
            let state = editor.shown_file().expect("no file is open").text.clone();
            state.update(cx, |state, cx| state.set_cursor_position(at, window, cx));
        });
        self.press(keys);
        self.a_second_later();
    }

    fn not_ready(&self, shown: &Shown) {
        self.cant_answer(method::LANGUAGE_SERVER_PLACES, shown);
    }

    pub(super) fn cant_answer(&self, method: &'static str, shown: &Shown) {
        let server = serde_json::from_value(self.server(shown)).expect("a server");
        let error = RpcError::language_server_not_ready(&server);
        self.takod.fail_with(method, error);
    }
}

fn bottom(picture: &Picture, height: u32) -> Picture {
    let row = (picture.width * 4) as usize;
    let from = (picture.height - height) as usize * row;
    Picture {
        width: picture.width,
        height,
        pixels: picture.pixels[from..].to_vec(),
    }
}

fn stacked(pictures: &[Picture]) -> Picture {
    Picture {
        width: pictures[0].width,
        height: pictures.iter().map(|picture| picture.height).sum(),
        pixels: pictures
            .iter()
            .flat_map(|picture| picture.pixels.clone())
            .collect(),
    }
}

fn every_state() -> Vec<Shown> {
    let with_file = |shown, file| Shown {
        file: Some(file),
        ..shown
    };
    let with_install = |shown, install| Shown {
        install: Some(install),
        ..shown
    };
    vec![
        rust("ask"),
        off("your_choice"),
        off("arms_worktree"),
        off("untrusted"),
        with_file(rust("changed"), "native/rust-toolchain.toml"),
        with_file(off("rust_analyzer_toml"), "native/rust-analyzer.toml"),
        with_file(off("repo_program"), "native/.cargo/config.toml"),
        with_install(rust("not_installed"), "rustup component add rust-analyzer"),
        rust("starting"),
        rust("running"),
        checked_rust(),
        rust("stopped"),
        Shown {
            reason: Some("memory allocation of 1610612736 bytes failed"),
            ..rust("failed")
        },
    ]
}

fn state_strips(mode: ThemeMode) -> Picture {
    let mut preview = Preview::start(mode, WINDOW);
    preview.open_retry(LAST_LINE, &rust("ask"));
    preview.arm_edits("native/rust-toolchain.toml");
    preview.expand();
    let mut strips: Vec<Picture> = every_state()
        .iter()
        .map(|shown| {
            preview.server_is(shown);
            bottom(&preview.picture(), STATUS_HEIGHT)
        })
        .collect();
    preview.open_with(
        NET,
        LAST_LINE,
        &Shown {
            install: Some("npm install -g typescript"),
            ..typescript("not_installed")
        },
    );
    strips.push(bottom(&preview.picture(), STATUS_HEIGHT));
    preview.server_is(&typescript("running"));
    preview.in_window(|window, _| window.activate_window());
    preview.press("f12");
    strips.push(bottom(&preview.picture(), STATUS_HEIGHT));
    preview.cx.advance_clock(Duration::from_secs(3));
    preview.cx.run_until_parked();
    preview.connector.reachable.store(false, Ordering::SeqCst);
    preview.takod.close();
    preview.cx.run_until_parked();
    strips.push(bottom(&preview.picture(), STATUS_HEIGHT));
    stacked(&strips)
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn language_server_state_screens() {
    let folder = output_folder();
    for (mode, name) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        let picture = state_strips(mode);
        write_png(&picture, &folder.join(format!("91-states-{name}.png")));
    }
    preview_editor("91-running", STATES, WINDOW, |preview| {
        preview.open_with(NET, 1, &typescript("running"))
    });
}

fn asks(preview: &mut Preview, shown: &Shown, choices: Value) {
    preview.open_retry(1, shown);
    preview.offers(choices);
    preview.press_status_button();
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn language_server_choice_screens() {
    let files = [toolchain("added"), config("sccache", None)];
    preview_editor("89-choice", CHOICE, WINDOW, |preview| {
        preview.open_retry(1, &rust("ask"));
        preview.expand();
        asks(preview, &rust("ask"), choices("rust", &files));
    });
    preview_editor("89-choice-in-the-right-pane", CHOICE, WINDOW, |preview| {
        asks(preview, &rust("ask"), choices("rust", &files))
    });
    preview_editor("89-choice-narrow", CHOICE, NARROW, |preview| {
        asks(preview, &rust("ask"), choices("rust", &files))
    });
    preview_editor("89-choice-typescript", CHOICE, WINDOW, |preview| {
        preview.open_with(NET, 1, &typescript("ask"));
        preview.expand();
        preview.offers(choices("typescript", &[]));
        preview.press_status_button();
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn language_server_choice_state_screens() {
    let open = |preview: &mut Preview| {
        preview.open_retry(1, &rust("ask"));
        preview.expand();
        asks(preview, &rust("ask"), choices("rust", &[]));
    };
    preview_editor("190-in-your-folder", CHOICE_STATES, WINDOW, |preview| {
        open(preview);
        preview.click(IT_RUNS_IN_YOUR_FOLDER);
    });
    preview_editor("190-off", CHOICE_STATES, WINDOW, |preview| {
        open(preview);
        preview.click(IT_RUNS_NOWHERE);
    });
    preview_editor("190-cant-save", CHOICE_STATES, WINDOW, |preview| {
        open(preview);
        preview.click(REPO_CODE_WITH_NO_FILES);
        preview.cant_save_with(SAVE);
    });
}

impl Preview {
    fn open_a_plain_folder(&mut self, file: &str, text: &str, shown: &Shown) {
        self.open_a_folder(file, text, shown, None);
    }

    fn open_a_scratch_folder(&mut self, file: &str, text: &str, shown: &Shown) {
        let scratch = self.files.root.join(COURSE);
        self.open_a_folder(file, text, shown, Some(&scratch));
    }

    fn open_a_folder(&mut self, file: &str, text: &str, shown: &Shown, scratch: Option<&Path>) {
        self.files.write(COURSE, file, text.as_bytes());
        let mut session = self.files.session(false);
        session["folders"] = json!([self.files.root.join(COURSE)]);
        session["repos"] = json!([]);
        session["arms"] = json!([]);
        session["scratch"] = json!(scratch);
        self.takod.set_reply(method::SESSION_GET, session.clone());
        self.takod
            .notify_app(method::SESSION_CHANGED, Some(session));
        self.cx.run_until_parked();
        let mut server = self.server(shown);
        server["worktree"] = json!(self.files.root.join(COURSE));
        self.takod.set_reply(method::LANGUAGE_SERVER_OPEN, server);
        self.open(COURSE, file, 1);
        self.expand();
    }

    fn asks_about_the_folder(&mut self, language: &str) {
        self.asks_about_the_folder_with(language, &[]);
    }

    fn asks_about_the_folder_with(&mut self, language: &str, files: &[Value]) {
        let mut offered = choices(language, files);
        offered["has_repo"] = json!(false);
        self.offers(offered);
        self.press_status_button();
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn language_server_no_repo_screens() {
    preview_editor("209-folder", NO_REPO, WINDOW, |preview| {
        preview.open_a_plain_folder(MAIN, MAIN_TEXT, &rust("ask"));
        preview.asks_about_the_folder("rust");
    });
    preview_editor("209-folder-typescript", NO_REPO, WINDOW, |preview| {
        preview.open_a_plain_folder(NET, NET_TEXT, &typescript("ask"));
        preview.asks_about_the_folder("typescript");
    });
    let in_scratch = |preview: &mut Preview, files: &[Value]| {
        preview.open_a_scratch_folder(MAIN, MAIN_TEXT, &rust("ask"));
        preview.asks_about_the_folder_with("rust", files);
    };
    preview_editor("209-scratch", NO_REPO, WINDOW, |preview| {
        in_scratch(preview, &[])
    });
    preview_editor("209-scratch-typescript", NO_REPO, WINDOW, |preview| {
        preview.open_a_scratch_folder(NET, NET_TEXT, &typescript("ask"));
        preview.asks_about_the_folder("typescript");
    });
    preview_editor("209-scratch-not-saved", NO_REPO, WINDOW, |preview| {
        in_scratch(preview, &[]);
        preview.cant_save_with(START_IN_SCRATCH_FOLDERS);
    });
    let files = [
        program_file(
            "rust-toolchain.toml",
            vec![
                line("added", "[toolchain]"),
                line("added", "channel = \"1.92.0\""),
            ],
            None,
        ),
        program_file(
            ".cargo/config.toml",
            vec![
                line("added", "[build]"),
                line("added", "rustc-wrapper = \"tools/rustc.sh\""),
            ],
            Some("tools/rustc.sh"),
        ),
    ];
    preview_editor("209-scratch-program-files", NO_REPO, WINDOW, |preview| {
        in_scratch(preview, &files)
    });
    preview_editor("209-before-you-choose", NO_REPO, WINDOW, |preview| {
        preview.open_a_plain_folder(MAIN, MAIN_TEXT, &rust("ask"));
    });
    preview_editor("209-after", NO_REPO, WINDOW, |preview| {
        preview.open_a_plain_folder(MAIN, MAIN_TEXT, &checked_rust());
    });
    preview_editor("209-repo", NO_REPO, WINDOW, |preview| {
        preview.open_retry(1, &rust("ask"));
        preview.expand();
        asks(preview, &rust("ask"), choices("rust", &[]));
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn answers_not_saved_yet_screens() {
    let open_again = |preview: &mut Preview| {
        preview.cant_save_with(SAVE);
        let asked = json!({"session": "web", "shown": true, "removed": 0});
        preview.takod.set_reply(method::ERROR_ASK, asked);
        preview.click(ASK_AN_AGENT);
        preview.press_status_button();
        preview.point_at(BESIDE_THE_CARD.0, BESIDE_THE_CARD.1);
    };
    preview_editor("198-no-saved-choice", NOT_SAVED_YET, WINDOW, |preview| {
        preview.open_retry(1, &rust("ask"));
        preview.expand();
        asks(preview, &rust("ask"), choices("rust", &[]));
        preview.click(IT_RUNS_IN_YOUR_FOLDER);
        preview.click(REPO_CODE_WITH_NO_FILES);
        open_again(preview);
    });
    let mut saved = choices("rust", &[]);
    saved["run_in"] = json!("off");
    saved["repo_code"] = json!("off");
    preview_editor("198-saved-choice", NOT_SAVED_YET, WINDOW, |preview| {
        preview.open_retry(1, &off("your_choice"));
        preview.expand();
        asks(preview, &off("your_choice"), saved.clone());
        preview.click(IT_RUNS_IN_YOUR_FOLDER);
        open_again(preview);
    });
    preview_editor("198-typescript", NOT_SAVED_YET, WINDOW, |preview| {
        preview.open_with(NET, 1, &typescript("ask"));
        preview.expand();
        preview.offers(choices("typescript", &[]));
        preview.press_status_button();
        preview.click(IT_RUNS_IN_YOUR_FOLDER);
        open_again(preview);
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn language_server_repo_program_screens() {
    let from_the_repo = Shown {
        file: Some("native/.cargo/config.toml"),
        ..off("repo_program")
    };
    let files = [
        toolchain("same"),
        config("tools/rustc.sh", Some("tools/rustc.sh")),
    ];
    let open = |preview: &mut Preview, files: &[Value]| {
        preview.open_retry(LAST_LINE, &from_the_repo);
        preview.expand();
        asks(preview, &from_the_repo, choices("rust", files));
    };
    let first = [toolchain("added"), files[1].clone()];
    preview_editor("183-never", REPO_PROGRAM, WINDOW, |preview| {
        open(preview, &first)
    });
    preview_editor("183-your-folder", REPO_PROGRAM, WINDOW, |preview| {
        open(preview, &first);
        preview.click(REPO_CODE_IN_YOUR_FOLDER);
    });
    let changed = program_file(
        "native/.cargo/config.toml",
        vec![
            line("same", "[build]"),
            line("removed", "rustc-wrapper = \"sccache\""),
            line("added", "rustc-wrapper = \"tools/rustc.sh\""),
        ],
        Some("tools/rustc.sh"),
    );
    preview_editor("183-writer-changed-it", REPO_PROGRAM, WINDOW, |preview| {
        preview.open_retry(LAST_LINE, &from_the_repo);
        preview.arm_edits("native/.cargo/config.toml");
        open(preview, &[toolchain("same"), changed.clone()]);
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn language_server_last_text_screens() {
    let lines = vec![line("added", "[env]"), line("added", "PATH = \"tools\"")];
    let mut env = program_file("native/.cargo/config.toml", lines, None);
    env["repo_programs"] = json!([{"name": "PATH=tools", "is_known": false}]);
    let files = [toolchain("added"), env];
    let can_run_code = Shown {
        file: Some("native/.cargo/config.toml"),
        ..off("repo_program")
    };
    let open = |preview: &mut Preview| {
        preview.open_retry(LAST_LINE, &can_run_code);
        preview.expand();
        asks(preview, &can_run_code, choices("rust", &files));
    };
    preview_editor("217-never", LAST_TEXTS, WINDOW, open);
    preview_editor("217-your-folder", LAST_TEXTS, WINDOW, |preview| {
        open(preview);
        preview.click(REPO_CODE_IN_YOUR_FOLDER);
    });
    let with_reason = |state, reason| Shown {
        reason: Some(reason),
        ..rust(state)
    };
    for (name, shown) in [
        (
            "217-looking",
            with_reason("starting", LOOKING_FOR_THE_PROGRAM),
        ),
        (
            "217-no-path",
            with_reason("not_installed", LACKS_YOUR_SHELLS_PATH),
        ),
    ] {
        preview_editor(name, LAST_TEXTS, WINDOW, |preview| {
            preview.open_retry(LAST_LINE, &shown);
            preview.expand();
        });
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn changed_program_file_screens() {
    let changed = Shown {
        file: Some("native/rust-toolchain.toml"),
        ..rust("changed")
    };
    let diff = vec![
        line("same", "[toolchain]"),
        line("removed", "channel = \"1.92.0\""),
        line("added", "channel = \"nightly-2026-12-01\""),
    ];
    let mut offered = choices(
        "rust",
        &[program_file("native/rust-toolchain.toml", diff, None)],
    );
    offered["run_in"] = json!("everywhere");
    offered["repo_code"] = json!("off");
    let open = |preview: &mut Preview| {
        preview.open_retry(1, &changed);
        preview.arm_edits("native/rust-toolchain.toml");
        preview.expand();
        asks(preview, &changed, offered.clone());
    };
    preview_editor("90-changed-program-file", REVIEW, WINDOW, open);
    preview_editor("196-cant-save", REVIEW_NOT_SAVED, WINDOW, |preview| {
        open(preview);
        preview.cant_save_with(ACCEPT_AND_START);
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn hover_and_problem_screens() {
    let running = typescript("running");
    preview_editor("12-hover", HOVER, WINDOW, |preview| {
        preview.open_with(NET, 15, &running);
        preview.knows_sleep();
        preview.mouse_on("sleep(Math", Modifiers::default());
    });
    preview_editor("12-hover-with-docs", HOVER, WINDOW, |preview| {
        preview.open_retry(1, &rust("running"));
        let about = "```rust\nsync_service::retry\n```\n\n```rust\npub fn backoff(attempt: u32) -> Duration\n```\n\n---\n\nHow long to wait before try `attempt`. See [the guide](https://example.com/retry).";
        let hover = json!({"version": 1, "text": about});
        preview
            .takod
            .set_reply(method::LANGUAGE_SERVER_HOVER, hover);
        preview.finds(PlaceKind::Definition, &[(RETRY, 5, "backoff")]);
        preview.mouse_on("backoff", Modifiers::default());
    });
    preview_editor("12-cmd-hover", HOVER, WINDOW, |preview| {
        preview.open_with(NET, 15, &running);
        preview.knows_sleep();
        preview.mouse_on("sleep(Math", Modifiers::command());
    });
    preview_editor("141-problems", PLACES_STATES, WINDOW, |preview| {
        preview.open_with(NET, 15, &running);
        let problem = json!({
            "start": {"line": 14, "column": 50},
            "end": {"line": 14, "column": 51},
            "severity": "error",
            "message": "',' or ')' expected.",
        });
        preview.found_problems(NET, json!([problem]));
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn find_uses_screens() {
    let running = typescript("running");
    let sizes = [
        ("140-find-uses", FIND_USES, WINDOW),
        ("146-find-uses-narrow", FIND_USES_NARROW, NARROW),
    ];
    for (name, mockup, window) in sizes {
        preview_editor(name, mockup, window, |preview| {
            preview.knows_sleep();
            preview.press_on(NET, (15, "sleep"), "shift-f12", &running);
            preview.press("down");
            preview.press("enter");
            preview.a_second_later();
            if window == WINDOW {
                preview.expand();
            }
        });
    }
    preview_editor("140-find-uses-right-pane", FIND_USES, WINDOW, |preview| {
        preview.knows_sleep();
        preview.press_on(NET, (15, "sleep"), "shift-f12", &running);
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn places_state_screens() {
    let running = typescript("running");
    let in_rust = rust("running");
    let on_backoff = (5, "Backoff");
    let write_rust = |preview: &mut Preview| {
        let files = [(BACKOFF, BACKOFF_TEXT), (JOBS, JOBS_TEXT)];
        for (file, text) in files {
            preview.files.write("sync-service", file, text.as_bytes());
        }
    };
    preview_editor("141-definitions", PLACES_STATES, WINDOW, |preview| {
        preview.knows_sleep();
        let several = [(TIME, 1, "sleep"), (POLL, 6, "sleep")];
        preview.finds(PlaceKind::Definition, &several);
        preview.press_on(NET, (15, "sleep"), "f12", &running);
    });
    preview_editor("141-too-many", PLACES_STATES, WINDOW, |preview| {
        preview.knows_sleep();
        preview.finds(PlaceKind::Uses, &USES_OF_SLEEP.repeat(125));
        preview.takod.set_total_places(1_204);
        preview.press_on(NET, (15, "sleep"), "shift-f12", &running);
    });
    preview_editor("141-implementations", PLACES_STATES, WINDOW, |preview| {
        write_rust(preview);
        let several = [
            (BACKOFF, 11, "Backoff"),
            (BACKOFF, 17, "Backoff"),
            (JOBS, 3, "Backoff"),
        ];
        preview.finds(PlaceKind::Uses, &several);
        preview.finds(PlaceKind::Implementation, &several);
        preview.press_on(BACKOFF, on_backoff, "right", &in_rust);
        preview.update(|workspace, window, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.find_implementations(window, cx));
        });
    });
    preview_editor("141-none", PLACES_STATES, WINDOW, |preview| {
        preview.press_on(NET, (6, "withRetry"), "shift-f12", &running);
    });
    preview_editor("141-loading", PLACES_STATES, WINDOW, |preview| {
        preview.press_on(NET, (6, "withRetry"), "shift-f12", &running);
        preview.update(|workspace, _, cx| {
            let editor = workspace.session_view().read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.make_the_list_wait(cx));
        });
    });
    let failed = Shown {
        reason: Some("memory allocation of 1610612736 bytes failed"),
        ..rust("failed")
    };
    let states = [
        ("141-failed", failed),
        ("141-reading", rust("starting")),
        ("141-no-answer", rust("running")),
    ];
    for (name, shown) in states {
        preview_editor(name, PLACES_STATES, WINDOW, |preview| {
            write_rust(preview);
            preview.not_ready(&shown);
            preview.press_on(BACKOFF, on_backoff, "shift-f12", &shown);
        });
    }
    preview_editor(
        "141-hover-before-the-count",
        PLACES_STATES,
        WINDOW,
        |preview| {
            preview.open_with(NET, 18, &running);
            preview.knows_sleep();
            preview.finds(PlaceKind::Uses, &[]);
            preview.mouse_on("sleep(Math", Modifiers::default());
        },
    );
    preview_editor(
        "141-hover-with-the-count",
        PLACES_STATES,
        WINDOW,
        |preview| {
            preview.open_with(NET, 18, &running);
            preview.knows_sleep();
            preview.mouse_on("sleep(Math", Modifiers::default());
        },
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn menu_screens() {
    let (x, y) = IN_THE_TEXT;
    let missing = Shown {
        install: Some("npm install -g typescript"),
        ..typescript("not_installed")
    };
    let states = [
        ("142-menu", NET, typescript("running")),
        ("142-menu-rust", RETRY, rust("running")),
        ("142-menu-no-server", NET, missing),
    ];
    for (name, file, shown) in states {
        preview_editor(name, MENU, WINDOW, |preview| {
            preview.open_with(file, 1, &shown);
            preview.right_click(x, y);
            preview.point_at(x + 60., y + FROM_THE_RIGHT_CLICK_TO_DEFINITION);
        });
    }
}
