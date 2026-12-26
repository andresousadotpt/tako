use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Action, AnyWindowHandle, AppContext, Entity, HeadlessAppContext, Keystroke, WindowHandle, px,
    size,
};
use gpui_component::input::RopeExt;
use gpui_platform_apple::AppleTextSystem;
use serde_json::json;
use tako_protocol::language_server::{
    CallDirection, CallId, ColoredName, CompletionRow, CompletionRowDocs, FileSymbol, Fix, FixId,
    FixKind, FunctionCall, Hint, HintKind, LanguageServerProblems, LineSpan, MAX_CALLS, MAX_COLORS,
    MAX_COMPLETION_ROWS, MAX_FIXES, MAX_HINTS, MAX_PROBLEMS, MAX_PROBLEMS_IN_CLOSED_FILES,
    MAX_SAME_SYMBOL, MAX_SYMBOLS, NameKind, Problem, Severity, Signature, SpanEdit, SymbolKind,
    TextPlace, TextSpan,
};
use tako_protocol::method;
use tako_protocol::types::SessionId;
use tako_testkit::FakeTakod;

use crate::actions::{ShowCalls, SwitchInlayHints};
use crate::assets;
use crate::connector::Connector;
use crate::editor::language_server::line_details::setting::SEMANTIC_COLORS;
use crate::editor::view::{EditorView, OpenInEditor};
use crate::fake_connector::FakeConnector;
use crate::measure::keys::{KEYS, Summary, keys};
use crate::measure::typing::middle_line;
use crate::previews::{SAMPLE_SESSION, SCREEN_HEIGHT, SCREEN_WIDTH, sample_arm, sample_takod};
use crate::shell;
use crate::workspace::{Selection, Workspace};

const TARGET: Duration = Duration::from_millis(16);
const YOUR_CARET_RESTS: Duration = Duration::from_millis(150);
const TARGET_FOR_THE_LIST: Duration = Duration::from_millis(100);
const LONGEST_WAIT_TO_SEND_AN_EDIT: Duration = Duration::from_millis(50);
const EVERY_WORD_YOU_TYPE: &str = "let_value_call_first_second_if_return";
const FORMATS: usize = 20;
const KEYS_AFTER_EACH_FORMAT: usize = 5;
const KEYS_WITH_THE_FIXES_OPEN: usize = 100;
const KEYS_WITH_CALLS_AND_HINTS: usize = 200;
const KEYS_WITH_COLORS: usize = 200;
const LINES_WITH_A_PREDICTION: usize = 100;
const YOU_PAUSE: Duration = Duration::from_millis(500);
const COLORS_ON_A_LINE: usize = 50;
const HINTS_ON_A_LINE: usize = 40;
const LONGEST_HINT: usize = 100;
const LINE_DETAILS_COME_AFTER: Duration = Duration::from_millis(400);
const WITH_A_SERVER: [&str; 2] = ["lines-1000.rs", "lines-34000.rs"];
const WITH_NO_SERVER: [&str; 2] = ["lines-2000.md", "one-long-line.rs"];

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
    takod.set_signature(Some(a_long_signature()));
    takod.set_same_symbol((0..MAX_SAME_SYMBOL).map(first_letter_of).collect());
}

fn a_name_at(caret: TextPlace, number: usize) -> CompletionRow {
    let name = format!("{EVERY_WORD_YOU_TYPE}_{number}");
    CompletionRow {
        label: name.clone(),
        detail: Some("fn(&str, Option<Duration>) -> Result<usize, Error>".to_string()),
        span: TextSpan {
            start: caret,
            end: caret,
        },
        text: name,
        needs_import: true,
    }
}

const LONGEST_DOCS: usize = 2_000;
const PART_OF_THE_DOCS: &str = "Sends the `text` to [a server](https://example.com).\n\n```rust\nlet sent = call(\"a\")?;\n```\n\n";

fn import_on_the_first_line() -> SpanEdit {
    SpanEdit {
        span: first_letter_of(0),
        text: "use std::time::Duration;\n".repeat(20),
    }
}

fn docs_of_a_name() -> CompletionRowDocs {
    CompletionRowDocs {
        detail: None,
        code: Some("pub fn call(input: &str) -> Result<usize, Error>".to_string()),
        docs: Some(PART_OF_THE_DOCS.repeat(LONGEST_DOCS / PART_OF_THE_DOCS.len())),
        import: vec![import_on_the_first_line()],
    }
}

fn as_many_fixes_as_a_server_may() -> Vec<Fix> {
    let fixes = (0..MAX_FIXES as u64).map(|number| Fix {
        id: FixId(number),
        title: format!("Import `std::collections::hash_map::HashMap{number}`"),
        kind: FixKind::QuickFix,
    });
    fixes.collect()
}

fn as_many_calls_as_a_server_may(file: &Path) -> Vec<FunctionCall> {
    let calls = (0..MAX_CALLS).map(|number| FunctionCall {
        id: CallId(number as u64 + 1),
        name: format!("call_{number}"),
        path: file.to_path_buf(),
        at: first_letter_of(number),
    });
    calls.collect()
}

fn as_many_colors_as_a_server_may(middle: usize) -> Vec<ColoredName> {
    let first = middle - MAX_COLORS / COLORS_ON_A_LINE / 2;
    let kinds = [NameKind::Type, NameKind::Constant, NameKind::Function];
    let names = (0..MAX_COLORS).zip(kinds.into_iter().cycle());
    let names = names.map(|(number, kind)| {
        let place = |column| TextPlace {
            line: (first + number / COLORS_ON_A_LINE) as u32,
            column: column as u32,
        };
        let column = number % COLORS_ON_A_LINE;
        ColoredName {
            span: TextSpan {
                start: place(column),
                end: place(column + 1),
            },
            kind,
        }
    });
    names.collect()
}

fn as_many_hints_as_a_server_may(middle: usize) -> Vec<Hint> {
    let first = middle - MAX_HINTS / HINTS_ON_A_LINE / 2;
    let hints = (0..MAX_HINTS).map(|number| Hint {
        at: TextPlace {
            line: (first + number / HINTS_ON_A_LINE) as u32,
            column: 0,
        },
        text: "h".repeat(LONGEST_HINT),
        kind: HintKind::Type,
    });
    hints.collect()
}

fn an_edit_on_each_line(lines: usize, indents: bool) -> Vec<SpanEdit> {
    let edits = (0..lines).map(|line| {
        let mut span = first_letter_of(line);
        if indents {
            span.end = span.start;
        }
        let text = if indents { " " } else { "" };
        SpanEdit {
            span,
            text: text.to_string(),
        }
    });
    edits.collect()
}

fn a_long_signature() -> Signature {
    let parameters: Vec<String> = (0..12)
        .map(|number| format!("parameter_{number}: Option<Duration>"))
        .collect();
    let mut label = "call(".to_string();
    let mut spans = Vec::new();
    for parameter in &parameters {
        let start = label.len() as u32;
        label.push_str(parameter);
        spans.push(LineSpan {
            start,
            end: label.len() as u32,
        });
        label.push_str(", ");
    }
    label.push_str(") -> Result<usize, Error>");
    Signature {
        label,
        parameters: spans,
        active: Some(1),
        docs: Some("Sends the text and waits. ".repeat(12)),
    }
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
        let opened = OpenInEditor::at_line(file.to_path_buf(), middle_line(file).unwrap());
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

    fn sent_version(&self) -> Option<i32> {
        let sent = self.takod.sent(method::LANGUAGE_SERVER_EDIT);
        let version = sent.last()?["version"].as_i64()?;
        i32::try_from(version).ok()
    }

    fn problems_arrive(&mut self, key: usize) {
        let folder = self.file.parent().unwrap();
        let closed = (0..MAX_PROBLEMS_IN_CLOSED_FILES / MAX_PROBLEMS)
            .map(|number| folder.join(format!("closed-{number}.rs")));
        let version = self.sent_version();
        let open = problems_after(self.file.clone(), version, key);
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

    fn the_most_names_match(&mut self) {
        let editor = self.editor();
        let caret = self.cx.update(|cx| {
            let state = editor.read(cx).shown_file().unwrap().text.read(cx);
            let caret = state.text().offset_to_point(state.cursor());
            TextPlace {
                line: caret.row as u32,
                column: caret.column as u32,
            }
        });
        let names = (0..MAX_COMPLETION_ROWS).map(|number| a_name_at(caret, number));
        let docs = vec![docs_of_a_name(); MAX_COMPLETION_ROWS];
        self.takod.set_completion(names.collect(), docs);
    }

    fn open_the_signature_on_an_empty_line(&mut self) {
        let window: AnyWindowHandle = self.window.into();
        for key in ["enter", "up", "shift-cmd-space"] {
            self.cx
                .update_window(window, |_, window, cx| {
                    window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx)
                })
                .unwrap();
            self.cx.advance_clock(YOUR_CARET_RESTS);
            self.settle();
        }
    }

    fn shows(&mut self) -> Shown {
        let editor = self.editor();
        self.cx.update(|cx| {
            let editor = editor.read(cx);
            Shown {
                names: editor.names_text(cx).map_or(0, |names| names.len()),
                has_a_signature: editor.signature_text().is_some(),
            }
        })
    }

    fn time_of(&mut self, key: &'static str) -> Duration {
        let window: AnyWindowHandle = self.window.into();
        let key = Keystroke::parse(key).unwrap().with_simulated_ime();
        self.cx
            .update_window(window, |_, window, cx| {
                let pressed = Instant::now();
                window.dispatch_keystroke(key, cx);
                window.draw(cx).clear(cx);
                pressed.elapsed()
            })
            .unwrap()
    }

    fn answer_and_draw(&mut self) -> Duration {
        let answered = Instant::now();
        self.cx.run_until_parked();
        self.draw();
        answered.elapsed()
    }

    fn after_your_text_is_sent(&mut self) {
        self.cx.advance_clock(YOUR_CARET_RESTS);
        self.settle();
    }

    fn press_keys_with_the_fixes_open(&mut self) -> Summary {
        self.takod.set_fixes(as_many_fixes_as_a_server_may());
        let editor = self.editor();
        let mut times = Vec::with_capacity(KEYS_WITH_THE_FIXES_OPEN);
        for _ in 0..KEYS_WITH_THE_FIXES_OPEN {
            self.after_your_text_is_sent();
            self.time_of("cmd-.");
            self.answer_and_draw();
            let shown = self.cx.update(|cx| editor.read(cx).fixes_text());
            assert_eq!(shown.map(|fixes| fixes.len()), Some(MAX_FIXES));
            times.push(self.time_of("x"));
        }
        Summary::of(times).unwrap()
    }

    fn run(&mut self, action: &dyn Action) {
        let editor = self.editor();
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                editor.update(cx, |editor, cx| {
                    editor.run_from_the_palette(action, window, cx);
                });
            })
            .unwrap();
        self.settle();
    }

    fn type_in_the_text_again(&mut self) {
        let editor = self.editor();
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                editor.update(cx, |editor, cx| editor.come_to_the_front(window, cx));
            })
            .unwrap();
        self.settle();
    }

    fn turn_the_colors_on(&mut self) {
        let settings = json!({SEMANTIC_COLORS: "on"});
        let settings = settings.as_object().unwrap().clone();
        self.takod.set_settings_file(settings);
        let changed = json!({"keys": [[SEMANTIC_COLORS]]});
        self.takod
            .notify_app(method::SETTINGS_CHANGED, Some(changed));
        self.settle();
    }

    fn finish_lines(&mut self, prediction: &serde_json::Value) -> FinishedLines {
        self.takod
            .set_reply(method::GHOST_PREDICTION_ASK, prediction);
        let editor = self.editor();
        let (mut letters, mut enters, mut rows) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..LINES_WITH_A_PREDICTION {
            letters.push(self.time_of("x"));
            enters.push(self.time_of("enter"));
            self.answer_and_draw();
            self.cx.advance_clock(YOU_PAUSE);
            rows.push(self.answer_and_draw());
            let shown = self.cx.update(|cx| editor.read(cx).shown_ghost(cx));
            assert_eq!(shown.is_some(), prediction["state"] == "line");
        }
        let asked = self.takod.sent(method::GHOST_PREDICTION_ASK).len();
        assert_eq!(asked % LINES_WITH_A_PREDICTION, 0);
        FinishedLines {
            letters: Summary::of(letters).unwrap(),
            enters: Summary::of(enters).unwrap(),
            rows: Summary::of(rows).unwrap(),
        }
    }

    fn press_keys_with_colors(&mut self) -> (Summary, Summary) {
        let middle = middle_line(&self.file).unwrap() as usize;
        let colors = as_many_colors_as_a_server_may(middle);
        self.takod.set_colors(colors);
        self.turn_the_colors_on();
        self.type_in_the_text_again();
        let (mut keys, mut answers) = (Vec::new(), Vec::new());
        for number in 0..KEYS_WITH_COLORS {
            self.cx.advance_clock(LINE_DETAILS_COME_AFTER);
            answers.push(self.answer_and_draw());
            let asked = self.takod.sent(method::LANGUAGE_SERVER_COLORS).len();
            assert!(asked > number, "{asked} of {number}");
            keys.push(self.time_of("x"));
        }
        let keys = Summary::of(keys).unwrap();
        (keys, Summary::of(answers).unwrap())
    }

    fn press_keys_with_calls_and_hints(&mut self) -> (Summary, Summary) {
        let calls = as_many_calls_as_a_server_may(&self.file);
        self.takod.set_calls(None, CallDirection::Callers, calls);
        let middle = middle_line(&self.file).unwrap() as usize;
        self.takod.set_hints(as_many_hints_as_a_server_may(middle));
        self.run(&ShowCalls);
        self.run(&SwitchInlayHints);
        self.type_in_the_text_again();
        let editor = self.editor();
        let (mut keys, mut answers) = (Vec::new(), Vec::new());
        for number in 0..KEYS_WITH_CALLS_AND_HINTS {
            let listed = self.cx.update(|cx| editor.read(cx).calls_text());
            assert!(listed.is_some_and(|rows| rows.len() >= MAX_CALLS));
            self.cx.advance_clock(LINE_DETAILS_COME_AFTER);
            answers.push(self.answer_and_draw());
            let asked = self.takod.sent(method::LANGUAGE_SERVER_HINTS).len();
            assert!(asked > number, "{asked} of {number}");
            keys.push(self.time_of("x"));
        }
        let keys = Summary::of(keys).unwrap();
        (keys, Summary::of(answers).unwrap())
    }

    fn press_keys_after_each_format(&mut self) -> (Summary, Summary) {
        let (mut keys, mut formats) = (Vec::new(), Vec::new());
        for number in 0..FORMATS {
            self.after_your_text_is_sent();
            let editor = self.editor();
            let (lines, length) = self.cx.update(|cx| {
                let text = editor.read(cx).shown_file().unwrap().now(cx);
                (text.lines_len(), text.len())
            });
            let lines = lines - 1;
            let edits = an_edit_on_each_line(lines, number % 2 == 0);
            self.takod.set_made_edits(edits);
            let pressed = self.time_of("shift-alt-f");
            formats.push(pressed + self.answer_and_draw());
            let changed = self.text_length().abs_diff(length);
            assert_eq!(changed, lines);
            for _ in 0..KEYS_AFTER_EACH_FORMAT {
                keys.push(self.time_of("x"));
                self.answer_and_draw();
            }
        }
        let keys = Summary::of(keys).unwrap();
        (keys, Summary::of(formats).unwrap())
    }

    fn press_each_key(&mut self) -> Times {
        let window: AnyWindowHandle = self.window.into();
        let mut times = Vec::with_capacity(KEYS);
        let mut list_times = Vec::new();
        let mut all_have_a_signature = true;
        for (number, key) in keys().enumerate() {
            self.problems_arrive(number);
            self.the_most_names_match();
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
            let answered = Instant::now();
            self.cx.run_until_parked();
            self.cx.advance_clock(LONGEST_WAIT_TO_SEND_AN_EDIT);
            self.cx.run_until_parked();
            self.draw();
            let list_time = time + LONGEST_WAIT_TO_SEND_AN_EDIT + answered.elapsed();
            let shown = self.shows();
            all_have_a_signature &= shown.has_a_signature;
            if shown.names > 0 {
                assert_eq!(shown.names, MAX_COMPLETION_ROWS);
                list_times.push(list_time);
            }
            self.cx.advance_clock(YOUR_CARET_RESTS);
            self.cx.run_until_parked();
        }
        Times {
            keys: Summary::of(times).unwrap(),
            lists: Summary::of(list_times),
            all_have_a_signature,
        }
    }
}

struct Shown {
    names: usize,
    has_a_signature: bool,
}

struct FinishedLines {
    letters: Summary,
    enters: Summary,
    rows: Summary,
}

struct Times {
    keys: Summary,
    lists: Option<Summary>,
    all_have_a_signature: bool,
}

fn measure(file: &Path) -> Times {
    let mut screen = Screen::open(file);
    let length = screen.text_length();
    screen.open_the_problems();
    screen.open_the_signature_on_an_empty_line();
    let times = screen.press_each_key();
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
    println!("{name}: {}, with {count}", times.keys.as_line());
    if let Some(lists) = &times.lists {
        println!("{name}, from a key to its list: {}", lists.as_line());
    }
    times
}

#[test]
#[ignore = "measures a release build with macOS's fonts: run with make check-typing"]
fn a_key_shows_in_under_16_ms_with_the_largest_edits() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().canonicalize().unwrap();
    write_samples(&folder);
    for sample in WITH_A_SERVER {
        let mut screen = Screen::open(&folder.join(sample));
        let with_fixes = screen.press_keys_with_the_fixes_open();
        println!("{sample}, with {MAX_FIXES} fixes: {}", with_fixes.as_line());
        let (after_a_format, format) = screen.press_keys_after_each_format();
        println!("{sample}, after a format: {}", after_a_format.as_line());
        println!("{sample}, the format itself: {}", format.as_line());
        assert!(with_fixes.percentile_99 < TARGET, "{sample}");
        assert!(after_a_format.percentile_99 < TARGET, "{sample}");
    }
}

#[test]
#[ignore = "measures a release build with macOS's fonts: run with make check-typing"]
fn a_key_shows_in_under_16_ms_with_the_most_calls_and_hints() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().canonicalize().unwrap();
    write_samples(&folder);
    for sample in WITH_A_SERVER {
        let mut screen = Screen::open(&folder.join(sample));
        let (keys, answers) = screen.press_keys_with_calls_and_hints();
        let with = format!("{MAX_CALLS} calls and {MAX_HINTS} hints");
        println!("{sample}, with {with}: {}", keys.as_line());
        println!("{sample}, the hints arrive: {}", answers.as_line());
        assert!(keys.percentile_99 < TARGET, "{sample}");
    }
}

#[test]
#[ignore = "measures a release build with macOS's fonts: run with make check-typing"]
fn a_key_shows_in_under_16_ms_with_a_ghost_prediction() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().canonicalize().unwrap();
    write_samples(&folder);
    for sample in WITH_A_SERVER {
        let mut screen = Screen::open(&folder.join(sample));
        let from = json!({"arm": "writer"});
        let line = json!({"state": "line", "text": "call(first)?;", "from": from});
        for (name, prediction) in [("no", json!({"state": "nothing"})), ("a", line)] {
            let times = screen.finish_lines(&prediction);
            let (letters, enters) = (&times.letters, &times.enters);
            println!(
                "{sample}, a letter, {name} prediction: {}",
                letters.as_line()
            );
            println!("{sample}, Enter, {name} prediction: {}", enters.as_line());
            println!(
                "{sample}, {name} prediction arrives: {}",
                times.rows.as_line()
            );
            assert!(letters.percentile_99 < TARGET, "{sample}");
            assert!(enters.percentile_99 < TARGET, "{sample}");
        }
    }
}

#[test]
#[ignore = "measures a release build with macOS's fonts: run with make check-typing"]
fn a_key_shows_in_under_16_ms_with_the_most_colors() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().canonicalize().unwrap();
    write_samples(&folder);
    for sample in WITH_A_SERVER {
        let mut screen = Screen::open(&folder.join(sample));
        let (keys, answers) = screen.press_keys_with_colors();
        println!("{sample}, with {MAX_COLORS} colors: {}", keys.as_line());
        println!("{sample}, the colors arrive: {}", answers.as_line());
        assert!(keys.percentile_99 < TARGET, "{sample}");
    }
}

#[test]
#[ignore = "measures a release build with macOS's fonts: run with make check-typing"]
fn a_key_shows_in_under_16_ms() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().canonicalize().unwrap();
    write_samples(&folder);
    for sample in WITH_A_SERVER {
        let times = measure(&folder.join(sample));
        assert!(times.keys.percentile_99 < TARGET, "{sample}");
        let lists = times.lists.expect("no key opened the list of names");
        assert!(lists.percentile_99 < TARGET_FOR_THE_LIST, "{sample}");
        assert!(times.all_have_a_signature, "{sample}");
    }
    for sample in WITH_NO_SERVER {
        let times = measure(&folder.join(sample));
        assert!(times.keys.percentile_99 < TARGET, "{sample}");
    }
}
