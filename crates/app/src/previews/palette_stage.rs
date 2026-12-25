use gpui::{Entity, PlatformInput};
use tempfile::TempDir;

use super::palette_shortcut::AnotherApp;
use super::terminal::{area, crop};
use super::*;
use crate::palette::panel::PalettePanel;
use crate::palette::view::{OnlyGroup, PaletteView};

pub const REPOS: [&str; 3] = ["sync-service", "web", "api"];
pub const LEFT: f32 = 48.;
pub const RIGHT: f32 = 728.;
const DRAWN_WIDTH: f32 = 664.;
const BESIDE_THE_CARD: f32 = 33.;
const ABOVE_THE_CARD: f32 = 20.;
pub const CARD: (f32, f32) = (420., 150.);
const RETINA: f32 = 2.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    OnlyOneGroup,
    EveryGroup,
    Panel,
    WithoutASession,
}

pub struct Stage {
    pub cx: HeadlessAppContext,
    window: WindowHandle<Workspace>,
    over: AnyWindowHandle,
    palette: Option<Entity<PaletteView>>,
    pub takod: Arc<FakeTakod>,
    connector: Arc<FakeConnector>,
    pub root: PathBuf,
    _temporary: TempDir,
}

impl Stage {
    pub fn start(mode: ThemeMode, shown: Shown) -> Stage {
        let temporary = tempfile::tempdir().expect("can't make a temp folder");
        let root = temporary.path().canonicalize();
        let root = root.expect("can't find the temp folder");
        let takod = sample_takod();
        takod.set_settings_file(appearance_setting(mode));
        let folders: Vec<PathBuf> = REPOS.iter().map(|name| root.join(name)).collect();
        let session = SessionSummary {
            session: SessionId(SAMPLE_SESSION.to_string()),
            title: SessionTitle::default(),
            folders: folders.clone(),
            scratch: None,
            state: SessionState::Running,
            waits_for: None,
            pull_requests_ended: None,
        };
        let has_a_session = shown != Shown::WithoutASession;
        takod.set_sessions(has_a_session.then_some(session).into_iter().collect());
        takod.set_reply(
            method::SESSION_GET,
            json!({
                "session": SAMPLE_SESSION, "folders": folders, "repos": [],
                "mode": "ask", "model": null, "arms": [],
            }),
        );
        let connector = Arc::new(FakeConnector::new(Arc::clone(&takod), true));
        let mut cx = headless_app();
        let used: Arc<dyn Connector> = connector.clone();
        cx.update(|cx| shell::set_up(used, Rc::new(|_| {}), cx));
        cx.run_until_parked();
        let screen = size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT));
        let window = cx
            .open_window(screen, |window, cx| {
                let connection = shell::connection(cx);
                cx.new(|cx| Workspace::new(connection, window, cx))
            })
            .expect("can't open the headless window");
        let mut stage = Stage {
            cx,
            window,
            over: window.into(),
            palette: None,
            takod,
            connector,
            root,
            _temporary: temporary,
        };
        if has_a_session {
            stage.change(|workspace, _, cx| workspace.select(Screen::session().selection, cx));
        }
        stage
    }

    pub fn open_the_palette(&mut self, shown: Shown, group: OnlyGroup) {
        if shown == Shown::Panel {
            self.open_the_panel();
        } else {
            let mut palette = None;
            self.change(|workspace, window, cx| {
                workspace.toggle_palette(window, cx);
                palette = workspace.palette().cloned();
            });
            self.palette = palette;
        }
        if shown != Shown::EveryGroup {
            self.in_the_palette(|palette, window, cx| palette.show_only(group, window, cx));
        }
    }

    pub fn picture(&mut self) -> Picture {
        picture_of(&mut self.cx, self.over)
    }

    pub fn lose_takod(&mut self) {
        self.connector.reachable.store(false, Ordering::SeqCst);
        self.takod.close();
        self.cx.run_until_parked();
    }

    fn open_the_panel(&mut self) {
        let mut on_screen = None;
        self.change(|workspace, _, _| on_screen = Some(workspace.on_screen()));
        let screen = size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT));
        let over = self.cx.open_window(screen, |window, cx| {
            let connection = shell::connection(cx);
            let panel = cx.new(|cx| PalettePanel::new(connection, on_screen, window, cx));
            cx.new(|_| AnotherApp { panel })
        });
        let over = over.expect("can't open the headless panel");
        self.over = over.into();
        let view = self.cx.update(|cx| {
            over.read(cx)
                .map(|app| app.panel.read(cx).view().clone())
                .ok()
        });
        self.palette = view;
        self.cx.run_until_parked();
    }

    pub fn change(
        &mut self,
        change: impl FnOnce(&mut Workspace, &mut gpui::Window, &mut gpui::Context<Workspace>),
    ) {
        self.cx
            .update(|cx| self.window.update(cx, change))
            .expect("can't change the window");
        self.cx.run_until_parked();
    }

    pub fn in_the_palette(
        &mut self,
        act: impl FnOnce(&mut PaletteView, &mut gpui::Window, &mut gpui::Context<PaletteView>),
    ) {
        let palette = self.palette.clone().expect("the palette isn't open");
        self.cx
            .update_window(self.over, |_, window, cx| {
                palette.update(cx, |palette, cx| act(palette, window, cx))
            })
            .expect("the window closed");
        self.cx.run_until_parked();
    }

    pub fn write(&mut self, text: &str) {
        self.in_the_palette(|palette, window, cx| palette.type_text(text, window, cx));
    }

    pub fn send(&mut self, input: PlatformInput) {
        self.cx
            .update_window(self.over, |_, window, cx| window.dispatch_event(input, cx))
            .expect("can't send the input");
        self.cx.run_until_parked();
    }
}

pub fn render_card(name: &str, height: f32, render: impl Fn(ThemeMode) -> Picture) -> Picture {
    let card = area(
        CARD.0 - BESIDE_THE_CARD,
        CARD.1 - ABOVE_THE_CARD,
        DRAWN_WIDTH,
        height,
    );
    let [light, dark] =
        [ThemeMode::Light, ThemeMode::Dark].map(|mode| crop(&render(mode), card, RETINA));
    let folder = output_folder();
    write_png(&light, &folder.join(format!("{name}-light.png")));
    write_png(&dark, &folder.join(format!("{name}-dark.png")));
    light
}

pub fn preview_card(
    name: &str,
    mockup: &str,
    (left, top): (f32, f32),
    height: f32,
    render: impl Fn(ThemeMode) -> Picture,
) {
    let light = render_card(name, height, render);
    let mockup = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(MOCKUPS)
        .join(mockup);
    let drawn = crop(&read_png(&mockup), area(left, top, DRAWN_WIDTH, height), 1.);
    write_png(
        &side_by_side(&drawn, &half_size(&light)),
        &output_folder().join(format!("{name}-side-by-side.png")),
    );
}
