use std::sync::atomic::Ordering;

use gpui::Modifiers;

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
const STATUS_HEIGHT: u32 = 2 * 56;
const STATES: &str = "editor/91-language-server-states";
const CHOICE: &str = "editor/89-language-server-choice";
const REVIEW: &str = "editor/90-changed-program-file";
const REPO_PROGRAM: &str = "editor/183-language-server-repo-program";
const HOVER: &str = "ship-a-feature/12-editor";
const PROBLEMS: &str = "code-intelligence/141-places-states";

struct Shown {
    language: &'static str,
    state: &'static str,
    reason: Option<&'static str>,
    file: Option<&'static str>,
    install: Option<&'static str>,
    repo_code: bool,
}

fn rust(state: &'static str) -> Shown {
    Shown {
        language: "rust",
        state,
        reason: None,
        file: None,
        install: None,
        repo_code: false,
    }
}

fn off(reason: &'static str) -> Shown {
    Shown {
        reason: Some(reason),
        ..rust("off")
    }
}

fn typescript(state: &'static str) -> Shown {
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

    fn open_with(&mut self, file: &str, line: u32, shown: &Shown) {
        self.files
            .write("sync-service", RETRY, RETRY_TEXT.as_bytes());
        self.files.write("sync-service", TIME, TIME_TEXT.as_bytes());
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

    fn found_problems(&mut self, file: &str, problems: Value) {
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
        let time = self.files.path("sync-service", TIME);
        let place = json!({"path": time, "at": {"line": 0, "column": 16}});
        let places = json!({"version": 1, "places": [place]});
        self.takod.set_reply(method::LANGUAGE_SERVER_PLACES, places);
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
        off("no_repo"),
        with_install(rust("not_installed"), "rustup component add rust-analyzer"),
        rust("starting"),
        rust("running"),
        Shown {
            repo_code: true,
            ..rust("running")
        },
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
    preview.takod.set_reply(
        method::LANGUAGE_SERVER_PLACES,
        json!({"version": 1, "places": []}),
    );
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
    preview_editor("90-changed-program-file", REVIEW, WINDOW, |preview| {
        preview.open_retry(1, &changed);
        preview.arm_edits("native/rust-toolchain.toml");
        preview.expand();
        asks(preview, &changed, offered.clone());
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
        let path = preview.files.path("sync-service", RETRY);
        let place = json!({"path": path, "at": {"line": 4, "column": 7}});
        let places = json!({"version": 1, "places": [place]});
        preview
            .takod
            .set_reply(method::LANGUAGE_SERVER_PLACES, places);
        preview.mouse_on("backoff", Modifiers::default());
    });
    preview_editor("12-cmd-hover", HOVER, WINDOW, |preview| {
        preview.open_with(NET, 15, &running);
        preview.knows_sleep();
        preview.mouse_on("sleep(Math", Modifiers::command());
    });
    preview_editor("141-problems", PROBLEMS, WINDOW, |preview| {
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
