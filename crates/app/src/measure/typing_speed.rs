use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, AppContext, Entity, HeadlessAppContext, Keystroke, WindowHandle, px, size,
};
use gpui_platform_apple::AppleTextSystem;
use serde_json::json;
use tako_protocol::language_server::{
    FileSymbol, LanguageServerProblems, MAX_PROBLEMS, MAX_PROBLEMS_IN_CLOSED_FILES,
    MAX_SAME_SYMBOL, MAX_SYMBOLS, Problem, Severity, SymbolKind, TextPlace, TextSpan,
};
use tako_protocol::method;
use tako_protocol::types::SessionId;
use tako_testkit::FakeTakod;

use crate::assets;
use crate::connector::Connector;
use crate::editor::view::{EditorView, OpenInEditor};
use crate::fake_connector::FakeConnector;
use crate::measure::keys::{KEYS, Summary, keys};
use crate::measure::typing::middle_line;
use crate::previews::{SAMPLE_SESSION, SCREEN_HEIGHT, SCREEN_WIDTH, sample_arm, sample_takod};
use crate::shell;
use crate::workspace::{Selection, Workspace};

const TARGET: Duration = Duration::from_millis(16);
const YOUR_CARET_RESTS: Duration = Duration::from_millis(150);
const SAMPLES: [&str; 4] = [
    "lines-1000.rs",
    "lines-34000.rs",
    "lines-2000.md",
    "one-long-line.rs",
];

fn write_samples(folder: &Path) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/typing-samples.sh");
    let written = Command::new(script).arg(folder).status().unwrap();
    assert!(written.success());
}

fn first_letter_of(line: usize) -> TextSpan {
    let place = |column| TextPlace {
        line: line as u32,
        column,
    };
    TextSpan {
        start: place(0),
        end: place(1),
    }
}

fn a_symbol_on(line: usize) -> FileSymbol {
    FileSymbol {
        name: format!("call_{line}"),
        kind: SymbolKind::Function,
        span: first_letter_of(line),
        at: first_letter_of(line).start,
        children: Vec::new(),
    }
}

fn answer_as_much_as_a_server_may(takod: &FakeTakod, file: &Path) {
    takod.set_reply(
        method::LANGUAGE_SERVER_OPEN,
        json!({
            "worktree": file.parent(),
            "language": "rust",
            "program": "rust-analyzer",
            "state": "running",
            "reason": null,
            "file": null,
            "install": null,
            "repo_code": true,
        }),
    );
    takod.set_symbols((0..MAX_SYMBOLS).map(a_symbol_on).collect());
    takod.set_same_symbol((0..MAX_SAME_SYMBOL).map(first_letter_of).collect());
}

fn a_problem_on(line: usize, key: usize) -> Problem {
    let span = first_letter_of(line);
    Problem {
        start: span.start,
        end: span.end,
        severity: Severity::Warning,
        message: format!("problem {line} after key {key}: this value is never used"),
        code: Some("unused_variables".to_string()),
    }
}

fn problems_after(file: PathBuf, version: Option<i32>, key: usize) -> LanguageServerProblems {
    let problems = (0..MAX_PROBLEMS).map(|line| a_problem_on(line, key));
    LanguageServerProblems {
        path: file,
        version,
        problems: problems.collect(),
    }
}

struct Screen {
    cx: HeadlessAppContext,
    window: WindowHandle<Workspace>,
    takod: Arc<FakeTakod>,
    file: PathBuf,
}

impl Screen {
    fn open(file: &Path) -> Screen {
        let takod = sample_takod();
        takod.set_reply(
            method::SESSION_GET,
            json!({
                "session": SAMPLE_SESSION,
                "folders": [file.parent()],
                "repos": [],
                "mode": "ask",
                "model": null,
                "arms": [sample_arm("writer", "codex", true)],
            }),
        );
        answer_as_much_as_a_server_may(&takod, file);
        let mut cx = HeadlessAppContext::with_asset_source(
            Arc::new(AppleTextSystem::new()),
            Arc::new(assets::source()),
        );
        let connector: Arc<dyn Connector> = Arc::new(FakeConnector::new(Arc::clone(&takod), true));
        cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
        cx.run_until_parked();
        let window = cx
            .open_window(size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT)), |window, cx| {
                let connection = shell::connection(cx);
                cx.new(|cx| Workspace::new(connection, window, cx))
            })
            .unwrap();
        let mut screen = Screen {
            cx,
            window,
            takod,
            file: file.to_path_buf(),
        };
        screen.settle();
        let session = Selection::Session(SessionId(SAMPLE_SESSION.to_string()));
        let opened = OpenInEditor {
            path: file.to_path_buf(),
            line: Some(middle_line(file).unwrap()),
        };
        screen
            .cx
            .update(|cx| window.update(cx, |workspace, _, cx| workspace.select(session, cx)))
            .unwrap();
        screen.settle();
        let editor = screen.editor();
        screen
            .cx
            .update_window(window.into(), |_, window, cx| {
                editor.update(cx, |editor, cx| editor.open(opened, window, cx));
            })
            .unwrap();
        screen.settle();
        screen
    }

    fn editor(&mut self) -> Entity<EditorView> {
        self.cx
            .update(|cx| {
                self.window.update(cx, |workspace, _, cx| {
                    workspace.session_view().read(cx).editor().clone()
                })
            })
            .unwrap()
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.cx.run_until_parked();
            self.draw();
        }
        self.cx.run_until_parked();
    }

    fn draw(&mut self) {
        let window: AnyWindowHandle = self.window.into();
        self.cx
            .update_window(window, |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
    }

    fn text_length(&mut self) -> usize {
        let editor = self.editor();
        self.cx.update(|cx| {
            let file = editor.read(cx).shown_file().expect("no file is open");
            assert!(!file.is_read_only());
            file.text.read(cx).text().len()
        })
    }

    fn open_the_problems(&mut self) {
        let window: AnyWindowHandle = self.window.into();
        let editor = self.editor();
        self.cx
            .update_window(window, |_, window, cx| {
                window.dispatch_keystroke(Keystroke::parse("shift-cmd-m").unwrap(), cx)
            })
            .unwrap();
        self.settle();
        self.cx
            .update_window(window, |_, window, cx| {
                editor.update(cx, |editor, cx| editor.come_to_the_front(window, cx));
            })
            .unwrap();
        self.settle();
    }

    fn problems_arrive(&mut self, key: usize) {
        let folder = self.file.parent().unwrap();
        let closed = (0..MAX_PROBLEMS_IN_CLOSED_FILES / MAX_PROBLEMS)
            .map(|number| folder.join(format!("closed-{number}.rs")));
        let version = i32::try_from(key).unwrap() + 1;
        let open = problems_after(self.file.clone(), Some(version), key);
        let closed = closed.map(|file| problems_after(file, None, key));
        for found in [open].into_iter().chain(closed) {
            let found = serde_json::to_value(found).unwrap();
            self.takod
                .notify_app(method::LANGUAGE_SERVER_PROBLEMS, Some(found));
        }
    }

    fn listed_problems(&mut self) -> Vec<String> {
        let editor = self.editor();
        self.cx.update(|cx| {
            let listed = editor.read(cx).problems_text();
            listed.expect("the list of problems isn't open")
        })
    }

    fn press_each_key(&mut self) -> Summary {
        let window: AnyWindowHandle = self.window.into();
        let mut times = Vec::with_capacity(KEYS);
        for (number, key) in keys().enumerate() {
            self.problems_arrive(number);
            self.cx.run_until_parked();
            let time = self
                .cx
                .update_window(window, |_, window, cx| {
                    let pressed = Instant::now();
                    window.dispatch_keystroke(key, cx);
                    window.draw(cx).clear(cx);
                    pressed.elapsed()
                })
                .unwrap();
            times.push(time);
            self.cx.run_until_parked();
            self.cx.advance_clock(YOUR_CARET_RESTS);
            self.cx.run_until_parked();
        }
        Summary::of(times).unwrap()
    }
}

fn measure(file: PathBuf) -> bool {
    let mut screen = Screen::open(&file);
    let length = screen.text_length();
    screen.open_the_problems();
    let summary = screen.press_each_key();
    assert!(screen.text_length() >= length + KEYS);
    let listed = screen.listed_problems();
    let is_from_the_last_key = |row: &String| row.contains(&format!("after key {}:", KEYS - 1));
    assert!(
        listed
            .iter()
            .skip(2)
            .step_by(MAX_PROBLEMS + 1)
            .all(is_from_the_last_key)
    );
    let name = file.file_name().unwrap().display();
    let count = listed.first().map_or("no problems", String::as_str);
    println!("{name}: {}, with {count}", summary.as_line());
    summary.percentile_99 < TARGET
}

#[test]
#[ignore = "measures a release build with macOS's fonts: run with make check-typing"]
fn a_key_shows_in_under_16_ms() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().canonicalize().unwrap();
    write_samples(&folder);
    let in_time = SAMPLES.map(|sample| measure(folder.join(sample)));
    assert_eq!(in_time, [true; SAMPLES.len()], "a key took 16 ms or more");
}
