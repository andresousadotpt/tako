use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, AppContext, HeadlessAppContext, PlatformInput, ScrollDelta, ScrollEvent,
    WindowHandle, point, px, size,
};
use gpui_platform_apple::AppleTextSystem;
use serde_json::{Value, json};
use tako_protocol::diff::{ChangedWords, FileDiff};
use tako_protocol::method;
use tako_protocol::task::DiffSide;
use tako_protocol::types::SessionId;
use tako_testkit::FakeTakod;

use crate::assets;
use crate::connector::Connector;
use crate::fake_connector::FakeConnector;
use crate::previews::right_pane::{sample_changed_file, sample_worktree, sample_worktree_folder};
use crate::previews::{SAMPLE_SESSION, SCREEN_HEIGHT, SCREEN_WIDTH, sample_takod};
use crate::shell;
use crate::workspace::{Selection, Workspace};

const REPO: &str = "sync-service";
const LINES: usize = 10_000;
const FRAMES: usize = 600;
const PASSES: usize = 3;
const SCROLL_PER_FRAME: f32 = 420.;
const FRAME_AT_120_FPS: Duration = Duration::from_micros(8_333);

fn path(file: usize) -> String {
    format!("src/file_{file:03}.rs")
}

fn diff_of(lines: usize) -> FileDiff {
    let mut patch = format!("@@ -1,{lines} +1,{lines} @@\n");
    let mut words = Vec::new();
    for line in 1..=lines {
        if line % 4 == 0 {
            for (sign, side, word) in [('-', DiffSide::Old, "old"), ('+', DiffSide::New, "new")] {
                writeln!(
                    patch,
                    "{sign}    let value_{line} = send(\"{word}\", {line}); // {word}"
                )
                .unwrap();
                words.push(ChangedWords {
                    side,
                    line: line as u32,
                    start: 8,
                    end: 14,
                });
            }
        } else {
            writeln!(
                patch,
                " pub fn call_{line}(input: &str) -> Result<usize, Error> {{ input.parse() }}"
            )
            .unwrap();
        }
    }
    FileDiff {
        patch,
        words,
        no_text: None,
        no_lines: None,
        revision: 1,
    }
}

fn takod_with(files: usize) -> Arc<FakeTakod> {
    let lines = LINES / files;
    let takod = sample_takod();
    let changed: Vec<Value> = (0..files)
        .map(|file| sample_changed_file(&path(file), lines / 4, lines / 4))
        .collect();
    let worktree = sample_worktree(REPO, "writer", &json!(changed));
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": [worktree]}));
    let folder = sample_worktree_folder(REPO);
    for file in 0..files {
        takod.set_diff(&folder, &path(file), diff_of(lines));
    }
    takod
}

struct Screen {
    cx: HeadlessAppContext,
    takod: Arc<FakeTakod>,
    workspace: WindowHandle<Workspace>,
}

impl Screen {
    fn open(takod: Arc<FakeTakod>) -> Screen {
        let mut cx = HeadlessAppContext::with_asset_source(
            Arc::new(AppleTextSystem::new()),
            Arc::new(assets::source()),
        );
        let connector: Arc<dyn Connector> = Arc::new(FakeConnector::new(Arc::clone(&takod), true));
        cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
        cx.run_until_parked();
        let workspace = cx
            .open_window(size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT)), |window, cx| {
                let connection = shell::connection(cx);
                cx.new(|cx| Workspace::new(connection, window, cx))
            })
            .expect("can't open the headless window");
        let mut screen = Screen {
            cx,
            takod,
            workspace,
        };
        screen.settle();
        let session = Selection::Session(SessionId(SAMPLE_SESSION.to_string()));
        screen
            .cx
            .update(|cx| workspace.update(cx, |workspace, _, cx| workspace.select(session, cx)))
            .expect("can't open the session");
        screen.settle();
        screen
    }

    fn settle(&mut self) {
        self.cx.run_until_parked();
        self.draw_after_scrolling(0.);
        self.cx.run_until_parked();
    }

    fn draw_after_scrolling(&mut self, distance: f32) -> Duration {
        let window: AnyWindowHandle = self.workspace.into();
        self.cx
            .update_window(window, |_, window, cx| {
                let started = Instant::now();
                window.dispatch_event(
                    PlatformInput::Scroll(ScrollEvent {
                        position: point(px(SCREEN_WIDTH - 200.), px(SCREEN_HEIGHT / 2.)),
                        delta: ScrollDelta::Pixels(point(px(0.), px(distance))),
                        ..ScrollEvent::default()
                    }),
                    cx,
                );
                window.refresh();
                window.draw(cx).clear(cx);
                started.elapsed()
            })
            .expect("the window closed")
    }

    fn load_every_file(&mut self, files: usize) {
        for _ in 0..FRAMES {
            self.draw_after_scrolling(-SCROLL_PER_FRAME);
            self.cx.run_until_parked();
        }
        assert_eq!(self.takod.sent(method::DIFF_GET).len(), files);
    }

    fn fastest_time_of_each_frame(&mut self) -> Vec<Duration> {
        let mut fastest = vec![Duration::MAX; FRAMES];
        for _ in 0..PASSES {
            self.draw_after_scrolling(SCROLL_PER_FRAME * 2. * FRAMES as f32);
            for frame in &mut fastest {
                *frame = self.draw_after_scrolling(-SCROLL_PER_FRAME).min(*frame);
            }
        }
        fastest
    }
}

fn measure(files: usize) -> bool {
    let mut screen = Screen::open(takod_with(files));
    screen.load_every_file(files);
    let mut frames = screen.fastest_time_of_each_frame();
    frames.sort();
    let milliseconds = |frame: Duration| frame.as_secs_f64() * 1000.;
    let slowest = frames[FRAMES - 1];
    println!(
        "{LINES} lines in {files} files: median {:.1} ms, 99th percentile {:.1} ms, slowest {:.1} ms",
        milliseconds(frames[FRAMES / 2]),
        milliseconds(frames[FRAMES * 99 / 100]),
        milliseconds(slowest),
    );
    slowest < FRAME_AT_120_FPS
}

#[test]
#[ignore = "measures a release build with macOS's fonts: run with make check-scroll"]
fn a_long_diff_scrolls_at_120_fps() {
    let in_time = [1, 100].map(measure);
    assert_eq!(in_time, [true, true], "a frame took longer than 8.3 ms");
}
