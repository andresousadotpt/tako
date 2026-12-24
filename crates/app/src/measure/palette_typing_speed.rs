use std::iter;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{AppContext, HeadlessAppContext, WindowHandle, px, size};
use gpui_platform_apple::AppleTextSystem;
use tako_protocol::file::{FileWithText, LineWithText, MAX_FOUND_LINES};
use tako_protocol::language_server::TextPlace;
use tako_testkit::FakeTakod;

use crate::assets;
use crate::connector::Connector;
use crate::fake_connector::FakeConnector;
use crate::measure::keys::{KEYS, Summary, keystroke};
use crate::palette::view::OnlyGroup;
use crate::previews::{SCREEN_HEIGHT, SCREEN_WIDTH, sample_takod};
use crate::shell;
use crate::workspace::Workspace;

const TARGET: Duration = Duration::from_millis(16);
const FILES: usize = 50;
const TYPED: &str = "retry";

struct TextSearch {
    cx: HeadlessAppContext,
    window: WindowHandle<Workspace>,
    takod: Arc<FakeTakod>,
}

impl TextSearch {
    fn open() -> TextSearch {
        let takod = sample_takod();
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
        cx.run_until_parked();
        cx.update(|cx| {
            window.update(cx, |workspace, window, cx| {
                workspace.toggle_palette(window, cx);
                let palette = workspace.palette().unwrap().clone();
                palette.update(cx, |palette, cx| {
                    palette.show_only(OnlyGroup::Text, window, cx)
                });
            })
        })
        .unwrap();
        let mut search = TextSearch { cx, window, takod };
        search.time_to_show();
        search
    }

    fn time_to_show(&mut self) -> Duration {
        let started = Instant::now();
        self.cx.run_until_parked();
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
            })
            .unwrap();
        started.elapsed()
    }

    fn press(&mut self, letter: char) -> Duration {
        let time = self.cx.update_window(self.window.into(), |_, window, cx| {
            let pressed = Instant::now();
            window.dispatch_keystroke(keystroke(letter), cx);
            window.draw(cx).clear(cx);
            pressed.elapsed()
        });
        self.cx.run_until_parked();
        time.unwrap()
    }

    fn lines_listed(&mut self) -> usize {
        self.cx.update(|cx| {
            let workspace = self.window.read(cx).unwrap();
            let palette = workspace.palette().unwrap().read(cx);
            palette.groups().iter().map(|group| group.rows.len()).sum()
        })
    }
}

fn a_file(number: usize) -> FileWithText {
    let lines = (0..MAX_FOUND_LINES / FILES).map(|line| {
        let at = TextPlace {
            line: line as u32,
            column: 6,
        };
        let text = format!("await retry(() => push(batch_{number}), options.tries)");
        LineWithText::new(at, text, iter::once(6..6 + TYPED.len()))
    });
    FileWithText {
        folder: PathBuf::from("/Users/example/code/api"),
        path: PathBuf::from(format!("src/file-{number}.ts")),
        repo: None,
        matches: lines.collect(),
    }
}

#[test]
#[ignore = "measures a release build with macOS's fonts: run with make check-typing"]
fn a_key_in_text_search_shows_in_under_16_ms() {
    let mut search = TextSearch::open();
    let mut keys = Vec::with_capacity(KEYS);
    let mut lines = Vec::with_capacity(KEYS);
    for letter in TYPED.chars().cycle().take(KEYS) {
        keys.push(search.press(letter));
        search.takod.find_text((0..FILES).map(a_file).collect());
        lines.push(search.time_to_show());
        assert_eq!(search.lines_listed(), MAX_FOUND_LINES);
    }
    let keys = Summary::of(keys).unwrap();
    println!("text search, a key: {}", keys.as_line());
    let lines = Summary::of(lines).unwrap();
    println!("text search, 1,000 lines arrive: {}", lines.as_line());
    assert!(keys.percentile_99 < TARGET, "a key took 16 ms or more");
}
