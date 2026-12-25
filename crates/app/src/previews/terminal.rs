use std::thread;
use std::time::{Duration, Instant};

use gpui::{
    ClipboardItem, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, Point, ScrollDelta, ScrollEvent, Size, point,
};
use tako_protocol::PROTOCOL;
use tako_protocol::storage::RepoId;
use tako_protocol::terminal::CantStartShellData;
use tako_protocol::types::{MismatchData, RunningTerminal, Status, TerminalId};

use super::right_pane::compared;
use super::*;
use crate::appearance::{self, Appearance};
use crate::side_pane::Tab;

mod composed_text;
mod links_and_clipboard;
mod open_in_terminal;
pub(super) mod outputs;

const LONGEST_WAIT: Duration = Duration::from_secs(5);
const SCALE: f32 = 2.;
const PANEL: Size<f32> = Size {
    width: 664.,
    height: 338.,
};
const PANEL_LEFT: f32 = 944.;
const PANEL_WINDOW_WIDTH: f32 = PANEL_LEFT + PANEL.width;
const TOP_BAR: f32 = 48.;
const TAB_BAR: f32 = 40.;
const CROSS_IN_A_WHOLE_WINDOW: f32 = 939.;

const PANEL_WITH_TABS: Frame = Frame {
    window: size_of(PANEL_WINDOW_WIDTH, TOP_BAR + PANEL.height),
    crop: Some(area(PANEL_LEFT, TOP_BAR, PANEL.width, PANEL.height)),
};
const fn shell_of_height(height: f32) -> Frame {
    Frame {
        window: size_of(PANEL_WINDOW_WIDTH, TOP_BAR + TAB_BAR + height),
        crop: Some(area(PANEL_LEFT, TOP_BAR + TAB_BAR, PANEL.width, height)),
    }
}
const PANEL_WITHOUT_TABS: Frame = shell_of_height(PANEL.height);
const WHOLE_WINDOW: Frame = Frame {
    window: size_of(SCREEN_WIDTH, SCREEN_HEIGHT),
    crop: None,
};
const DIALOG_TOP: f32 = 245.;

const fn around_a_dialog(drawn_top: f32) -> Frame {
    Frame {
        window: size_of(SCREEN_WIDTH, SCREEN_HEIGHT),
        crop: Some(area(
            (SCREEN_WIDTH - PANEL.width) / 2.,
            DIALOG_TOP - drawn_top,
            PANEL.width,
            PANEL.height,
        )),
    }
}

const TOP_LEFT: Area = area(48., 148., PANEL.width, PANEL.height);
const TOP_RIGHT: Area = area(728., 148., PANEL.width, PANEL.height);
const BOTTOM_LEFT: Area = area(48., 536., PANEL.width, PANEL.height);
const BOTTOM_RIGHT: Area = area(728., 536., PANEL.width, PANEL.height);

#[derive(Clone, Copy)]
pub(super) struct Area {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

pub(super) const fn area(left: f32, top: f32, width: f32, height: f32) -> Area {
    Area {
        left,
        top,
        width,
        height,
    }
}

const fn size_of(width: f32, height: f32) -> Size<f32> {
    Size { width, height }
}

#[derive(Clone, Copy)]
struct Frame {
    window: Size<f32>,
    crop: Option<Area>,
}

struct Mockup {
    file: &'static str,
    area: Option<Area>,
}

struct Setup {
    terminals: Vec<Value>,
    output: &'static str,
    prepare: fn(&FakeTakod),
    act: fn(&mut Stage),
}

struct Stage {
    cx: HeadlessAppContext,
    window: WindowHandle<Workspace>,
    takod: Arc<FakeTakod>,
    connector: Arc<FakeConnector>,
}

impl Stage {
    fn open(mode: ThemeMode, frame: Frame, setup: &Setup) -> Stage {
        let mut cx = headless_app();
        cx.allow_parking();
        let takod = compared();
        takod.set_settings_file(appearance_setting(mode));
        takod.set_reply(method::TERMINAL_LIST, json!({"terminals": setup.terminals}));
        (setup.prepare)(&takod);
        let connector = Arc::new(FakeConnector::new(Arc::clone(&takod), true));
        connector.set_output("1", setup.output);
        let shell_connector: Arc<dyn Connector> = connector.clone();
        cx.update(|cx| shell::set_up(shell_connector, Rc::new(|_| {}), cx));
        cx.run_until_parked();
        cx.update(|cx| appearance::choose(chosen(mode), cx));
        let window_size = size(px(frame.window.width), px(frame.window.height));
        let window = cx
            .open_window(window_size, |window, cx| {
                let connection = shell::connection(cx);
                cx.new(|cx| Workspace::new(connection, window, cx))
            })
            .expect("can't open the headless window");
        let mut stage = Stage {
            cx,
            window,
            takod,
            connector,
        };
        stage.show_the_terminal();
        (setup.act)(&mut stage);
        stage
    }

    fn show_the_terminal(&mut self) {
        self.change(|workspace, _, cx| workspace.select(Screen::session().selection, cx));
        self.picture();
        self.change(|workspace, window, cx| {
            window.activate_window();
            let pane = workspace.session_view().read(cx).side_pane().clone();
            pane.update(cx, |pane, cx| pane.pick(Tab::Terminal, cx));
        });
        self.settle();
    }

    fn change(
        &mut self,
        change: impl FnOnce(&mut Workspace, &mut gpui::Window, &mut gpui::Context<Workspace>),
    ) {
        self.cx.run_until_parked();
        self.cx
            .update(|cx| self.window.update(cx, change))
            .expect("can't change the window");
        self.cx.run_until_parked();
    }

    fn settle(&mut self) {
        settle(self.window, &mut self.cx);
    }

    fn send(&mut self, input: PlatformInput) {
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                window.dispatch_event(input, cx)
            })
            .expect("can't send the input");
        self.settle();
    }

    fn point_at(&mut self, position: Point<f32>) {
        self.send(PlatformInput::MouseMove(MouseMoveEvent {
            position: point(px(position.x), px(position.y)),
            pressed_button: None,
            modifiers: Modifiers::none(),
        }));
    }

    fn click(&mut self, position: Point<f32>) {
        self.point_at(position);
        let position = point(px(position.x), px(position.y));
        self.send(PlatformInput::MouseDown(MouseDownEvent {
            position,
            button: MouseButton::Left,
            click_count: 1,
            ..MouseDownEvent::default()
        }));
        self.send(PlatformInput::MouseUp(MouseUpEvent {
            position,
            button: MouseButton::Left,
            click_count: 1,
            ..MouseUpEvent::default()
        }));
    }

    fn scroll(&mut self, position: Point<f32>, distance: f32) {
        self.send(PlatformInput::Scroll(ScrollEvent {
            position: point(px(position.x), px(position.y)),
            delta: ScrollDelta::Pixels(point(px(0.), px(distance))),
            ..ScrollEvent::default()
        }));
    }

    fn press(&mut self, keys: &'static str) {
        let keystroke = Keystroke::parse(keys).expect("the keystroke doesn't parse");
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                window.dispatch_keystroke(keystroke, cx)
            })
            .expect("can't press the keys");
        self.settle();
    }

    fn picture(&mut self) -> Picture {
        picture_of(self.window, &mut self.cx)
    }
}

pub(super) fn settle(window: WindowHandle<Workspace>, cx: &mut HeadlessAppContext) {
    let started = Instant::now();
    let mut before = picture_of(window, cx);
    loop {
        thread::sleep(Duration::from_millis(60));
        let now = picture_of(window, cx);
        if now.pixels == before.pixels {
            return;
        }
        assert!(
            started.elapsed() < LONGEST_WAIT,
            "the window keeps changing"
        );
        before = now;
    }
}

pub(super) fn picture_of(window: WindowHandle<Workspace>, cx: &mut HeadlessAppContext) -> Picture {
    cx.run_until_parked();
    let image = cx
        .capture_screenshot(window.into())
        .expect("can't render the window");
    Picture {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    }
}

pub(super) fn crop(picture: &Picture, area: Area, scale: f32) -> Picture {
    let cells = |length: f32| (length * scale) as u32;
    let (left, top) = (cells(area.left), cells(area.top));
    let width = cells(area.width).min(picture.width - left);
    let height = cells(area.height).min(picture.height - top);
    let pixels = (top..top + height)
        .flat_map(|row| {
            let from = ((row * picture.width + left) * 4) as usize;
            &picture.pixels[from..from + (width * 4) as usize]
        })
        .copied()
        .collect();
    Picture {
        width,
        height,
        pixels,
    }
}

fn render_terminal(mode: ThemeMode, frame: Frame, setup: &Setup) -> Picture {
    let picture = Stage::open(mode, frame, setup).picture();
    match frame.crop {
        Some(area) => crop(&picture, area, SCALE),
        None => picture,
    }
}

fn chosen(mode: ThemeMode) -> Appearance {
    if mode.is_dark() {
        Appearance::Dark
    } else {
        Appearance::Light
    }
}

fn preview_terminal(name: &str, mockup: Mockup, frame: Frame, setup: &Setup) {
    let light = render_terminal(ThemeMode::Light, frame, setup);
    let dark = render_terminal(ThemeMode::Dark, frame, setup);
    save_preview(name, mockup, &light, &dark);
}

fn save_preview(name: &str, mockup: Mockup, light: &Picture, dark: &Picture) {
    let folder = output_folder();
    write_png(light, &folder.join(format!("{name}-light.png")));
    write_png(dark, &folder.join(format!("{name}-dark.png")));
    let drawn = read_png(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(MOCKUPS)
            .join(mockup.file),
    );
    let drawn = match mockup.area {
        Some(area) => crop(&drawn, area, 1.),
        None => drawn,
    };
    write_png(
        &side_by_side(&drawn, &half_size(light)),
        &folder.join(format!("{name}-side-by-side.png")),
    );
}

pub(super) fn sample_terminal(id: &str, folder: &str, title: &str) -> Value {
    json!({
        "terminal": id,
        "session": SAMPLE_SESSION,
        "folder": sample_folder(folder),
        "arm": null,
        "title": title,
        "program": null,
        "exit": null,
    })
}

fn failed_terminal(id: &str, folder: &str, title: &str) -> Value {
    let mut terminal = sample_terminal(id, folder, title);
    terminal["exit"] = json!({"code": 1});
    terminal
}

fn nothing(_: &FakeTakod) {}

fn no_act(_: &mut Stage) {}

const fn in_the_pane(left: f32, top: f32) -> Point<f32> {
    Point {
        x: PANEL_LEFT + left,
        y: TOP_BAR + TAB_BAR + top,
    }
}

const FIRST_TERMINAL: Point<f32> = in_the_pane(60., 18.);

fn pick_the_first(stage: &mut Stage) {
    stage.click(FIRST_TERMINAL);
}

const OPEN_AND_SWITCH: &str = "terminal/70-open-and-switch.png";
const SHELL_ENDS: &str = "terminal/71-shell-ends.png";
const QUESTIONS: &str = "terminal/73-questions.png";

fn part_of(file: &'static str, area: Area) -> Mockup {
    Mockup {
        file,
        area: Some(area),
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn terminal_screens() {
    let setup = Setup {
        terminals: vec![sample_terminal("1", "sync-service", "pnpm test")],
        output: outputs::TESTS,
        prepare: nothing,
        act: no_act,
    };
    let drawn = Mockup {
        file: "terminal/68-terminal.png",
        area: None,
    };
    preview_terminal("68-terminal", drawn, WHOLE_WINDOW, &setup);
    let empty = Setup {
        terminals: Vec::new(),
        output: "",
        prepare: nothing,
        act: no_act,
    };
    preview_terminal(
        "70-no-terminal",
        part_of(OPEN_AND_SWITCH, TOP_LEFT),
        PANEL_WITH_TABS,
        &empty,
    );
}

fn six_terminals() -> Vec<Value> {
    let mut in_a_worktree = sample_terminal("5", "sync-service", "zsh");
    in_a_worktree["folder"] = sample_arm("writer", "codex", true)["worktree"].clone();
    vec![
        sample_terminal("1", "web", "npm run dev"),
        sample_terminal("2", "sync-service", "pnpm test"),
        failed_terminal("3", "sync-service", "zsh"),
        sample_terminal("4", "api", "cargo watch -x test"),
        in_a_worktree,
        sample_terminal("6", "web", "zsh"),
    ]
}

fn fifty_terminals() -> Vec<Value> {
    (1..=50)
        .map(|id| match id {
            1 => sample_terminal("1", "web", "npm run dev"),
            2 => sample_terminal("2", "sync-service", "pnpm test"),
            other => sample_terminal(&other.to_string(), "sync-service", "zsh"),
        })
        .collect()
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn several_terminal_screens() {
    let folders = Setup {
        terminals: vec![sample_terminal("1", "sync-service", "zsh")],
        output: "sync-service tako/retry % ",
        prepare: nothing,
        act: |stage| {
            stage.click(in_the_pane(123., 18.));
            stage.point_at(in_the_pane(300., 83.));
        },
    };
    let drawn = |area| part_of(OPEN_AND_SWITCH, area);
    preview_terminal("70-folders", drawn(TOP_RIGHT), PANEL_WITH_TABS, &folders);
    let list = Setup {
        terminals: six_terminals(),
        output: outputs::DEV_SERVER,
        prepare: nothing,
        act: |stage| {
            pick_the_first(stage);
            stage.click(in_the_pane(530., 18.));
            stage.point_at(in_the_pane(490., 208.));
        },
    };
    preview_terminal("70-list", drawn(BOTTOM_LEFT), PANEL_WITH_TABS, &list);
    let hovered = Setup {
        act: |stage| {
            pick_the_first(stage);
            stage.point_at(in_the_pane(200., 18.));
        },
        ..list
    };
    preview_terminal("70-hovered", drawn(BOTTOM_LEFT), PANEL_WITH_TABS, &hovered);
    let limit = Setup {
        terminals: fifty_terminals(),
        output: outputs::DEV_SERVER,
        prepare: |takod| {
            takod.fail_with(method::TERMINAL_OPEN, RpcError::too_many_terminals(50));
        },
        act: |stage| {
            pick_the_first(stage);
            stage.click(in_the_pane(598., 18.));
            stage.click(in_the_pane(450., 83.));
        },
    };
    preview_terminal("70-limit", drawn(BOTTOM_RIGHT), PANEL_WITH_TABS, &limit);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn terminal_color_screens() {
    let tall = Frame {
        window: size_of(PANEL_WINDOW_WIDTH, SCREEN_HEIGHT),
        crop: Some(area(
            PANEL_LEFT,
            TOP_BAR,
            PANEL.width,
            SCREEN_HEIGHT - TOP_BAR,
        )),
    };
    let drawn = |area| part_of("terminal/69-colors.png", area);
    let colors = Setup {
        terminals: vec![sample_terminal("1", "sync-service", "zsh")],
        output: outputs::COLORS,
        prepare: nothing,
        act: no_act,
    };
    let every_color = area(48., 150., 660., 616.);
    preview_terminal("69-colors", drawn(every_color), tall, &colors);
    let scrolled = Setup {
        output: outputs::LOG,
        act: |stage| stage.scroll(point(PANEL_LEFT + 300., 200.), 400.),
        ..colors
    };
    let log = area(48., 390., 660., 158.);
    preview_terminal("69-scrolled-up", drawn(log), PANEL_WITHOUT_TABS, &scrolled);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn terminal_end_screens() {
    let ended = Setup {
        terminals: vec![
            failed_terminal("1", "web", "npm run dev"),
            sample_terminal("2", "sync-service", "zsh"),
        ],
        output: outputs::PORT_IN_USE,
        prepare: nothing,
        act: pick_the_first,
    };
    preview_terminal(
        "71-shell-ended",
        part_of(SHELL_ENDS, TOP_LEFT),
        PANEL_WITHOUT_TABS,
        &ended,
    );
    let cant_start = Setup {
        terminals: Vec::new(),
        output: "",
        prepare: |takod| {
            let failed = RpcError::cant_start_shell(CantStartShellData {
                command: PathBuf::from("/bin/zsh"),
                reason: "permission denied".to_string(),
            });
            takod.fail_with(method::TERMINAL_OPEN, failed);
        },
        act: |stage| stage.click(point(PANEL_LEFT + 100., TOP_BAR + 184.)),
    };
    preview_terminal(
        "71-cant-start",
        part_of(SHELL_ENDS, TOP_RIGHT),
        PANEL_WITHOUT_TABS,
        &cant_start,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn lost_terminal_screens() {
    let two_shells = || {
        vec![
            sample_terminal("1", "web", "npm run dev"),
            sample_terminal("2", "sync-service", "zsh"),
        ]
    };
    let lost = Setup {
        terminals: two_shells(),
        output: outputs::DEV_SERVER,
        prepare: nothing,
        act: |stage| {
            pick_the_first(stage);
            stage
                .connector
                .refuses_terminals
                .store(true, Ordering::SeqCst);
            stage.connector.close_shells();
            for _ in 0..8 {
                stage.settle();
                stage.cx.advance_clock(Duration::from_secs(1));
            }
        },
    };
    preview_terminal(
        "71-lost",
        part_of(SHELL_ENDS, BOTTOM_LEFT),
        PANEL_WITHOUT_TABS,
        &lost,
    );
    let crashed = Setup {
        act: |stage| {
            pick_the_first(stage);
            stage
                .takod
                .set_reply(method::TERMINAL_LIST, json!({"terminals": []}));
            stage.connector.close_shells();
            stage.takod.crash();
            for _ in 0..4 {
                stage.settle();
                stage.cx.advance_clock(Duration::from_secs(1));
            }
        },
        ..lost
    };
    preview_terminal(
        "71-takod-crashed",
        part_of(SHELL_ENDS, BOTTOM_RIGHT),
        PANEL_WITHOUT_TABS,
        &crashed,
    );
}

fn an_old_takod_with_two_shells(takod: &FakeTakod) {
    let shell = |folder: &str, title: &str, session_title: &str| RunningTerminal {
        terminal: TerminalId(title.to_string()),
        session: SessionId(folder.to_string()),
        folder: Some(sample_folder(folder)),
        repo: Some(RepoId(format!("github.com/example/{folder}"))),
        cli: None,
        title: title.to_string(),
        session_title: Some(session_title.to_string()),
    };
    takod.fail_hello_with(RpcError::protocol_mismatch(
        PROTOCOL,
        MismatchData {
            takod_protocol: PROTOCOL - 1,
            takod_version: "0.1.0".to_string(),
            arms: 0,
            bots: 0,
            shells: 2,
        },
    ));
    takod.set_status(Status {
        shells: 2,
        terminals: vec![
            shell("web", "npm run dev", "Add retry to sync client"),
            shell("api", "cargo watch", "Why is the cache cold?"),
        ],
        ..Status::default()
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn terminal_question_screens() {
    let paste = Setup {
        terminals: vec![sample_terminal("1", "web", "zsh")],
        output: "web % ",
        prepare: nothing,
        act: |stage| {
            let copied = "cd ~/dev/web\nnpm install\nnpm run dev\n".to_string();
            stage
                .cx
                .update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(copied)));
            stage.press("cmd-v");
        },
    };
    preview_terminal(
        "73-paste",
        part_of(QUESTIONS, BOTTOM_LEFT),
        around_a_dialog(49.),
        &paste,
    );
    let mut running = sample_terminal("1", "web", "zsh");
    running["program"] = json!("npm run dev");
    let close = Setup {
        terminals: vec![running],
        output: "web % npm run dev",
        prepare: nothing,
        act: |stage| stage.click(point(CROSS_IN_A_WHOLE_WINDOW, TOP_BAR + TAB_BAR + 18.)),
    };
    preview_terminal(
        "73-close",
        part_of(QUESTIONS, TOP_LEFT),
        around_a_dialog(107.),
        &close,
    );
    let restart = Setup {
        terminals: Vec::new(),
        output: "",
        prepare: an_old_takod_with_two_shells,
        act: no_act,
    };
    preview_terminal(
        "73-restart",
        part_of(QUESTIONS, BOTTOM_RIGHT),
        around_a_dialog(65.),
        &restart,
    );
}
