use gpui::{Entity, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput};
use tako_protocol::file::{FileWithText, LineWithText, TextFound, UnreadFolder};
use tako_protocol::language_server::TextPlace;
use tako_protocol::storage::RepoId;
use tempfile::TempDir;

use super::palette_shortcut::AnotherApp;
use super::terminal::{Area, area, crop};
use super::*;
use crate::editor::view::OpenInEditor;
use crate::palette::panel::PalettePanel;
use crate::palette::view::PaletteView;

const MOCKUP: &str = "code-intelligence/148-palette-text-search.png";
const REPOS: [&str; 3] = ["sync-service", "web", "api"];
const LEFT: f32 = 48.;
const RIGHT: f32 = 728.;
const DRAWN_WIDTH: f32 = 664.;
const BESIDE_THE_CARD: f32 = 33.;
const ABOVE_THE_CARD: f32 = 20.;
const CARD: (f32, f32) = (420., 150.);
const SWITCHES_MIDDLE: f32 = 69.;
const MATCH_CASE: f32 = 60.;
const PATTERN: f32 = 235.;
const RETINA: f32 = 2.;
const QUEUE: &str = "src/sync/queue.ts";
const QUEUE_TEXT: &str = "// Sends the batches.
import { withRetry } from '../lib/net'

export class Queue {
  constructor(private options: Options) {}

  private batches: Batch[] = []

  add(batch: Batch) {
    this.batches.push(batch)
  }

  async flush() {
    for (const batch of this.batches) {
      await this.send(batch)
    }
    this.batches = []
  }

  private async send(batch: Batch) {
    const push = this.options.push
    await withRetry(() => push(batch), this.options.tries)
  }
}
";

type Lines = &'static [(u32, &'static str)];

struct Look {
    typed: &'static str,
    clicks: &'static [f32],
    lit: &'static str,
    files: Vec<(&'static str, &'static str, Lines)>,
    has_unsaved_text: bool,
    searching: &'static [&'static str],
    failed: &'static [&'static str],
    cut_short: bool,
    place: Shown,
    act: fn(&mut Stage),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    TextSearch,
    Palette,
    Panel,
    WithoutASession,
}

impl Look {
    fn typed(typed: &'static str) -> Look {
        Look {
            typed,
            clicks: &[],
            lit: typed,
            files: Vec::new(),
            has_unsaved_text: false,
            searching: &[],
            failed: &[],
            cut_short: false,
            place: Shown::TextSearch,
            act: |_| {},
        }
    }

    fn with_two_files() -> Look {
        Look {
            clicks: &[MATCH_CASE],
            files: vec![NET, (REPOS[0], QUEUE, &[])],
            has_unsaved_text: true,
            ..Look::typed("withRetry")
        }
    }

    fn found(&self, takod: &FakeTakod, root: &Path) -> TextFound {
        let files = self.files.iter().map(|(repo, path, lines)| FileWithText {
            folder: root.join(repo),
            path: PathBuf::from(path),
            repo: Some(RepoId(format!("github.com/acme/{repo}"))),
            matches: lines.iter().map(|line| self.line(*line)).collect(),
        });
        let failed = self.failed.iter().map(|name| UnreadFolder {
            folder: sample_folder(name),
            reason: "permission denied".to_string(),
        });
        TextFound {
            search: takod.newest_text_search(),
            files: files.collect(),
            searching: self.searching.iter().map(|name| root.join(name)).collect(),
            failed: failed.collect(),
            cut_short: self.cut_short,
            done: self.searching.is_empty(),
        }
    }

    fn line(&self, (number, text): (u32, &'static str)) -> LineWithText {
        let spans = text.match_indices(self.lit);
        let end_of = |start: usize, lit: &str| match text.rfind(')') {
            Some(last) if self.clicks.contains(&PATTERN) => last + 1,
            _ => start + lit.len(),
        };
        let spans = spans.map(|(start, lit)| start..end_of(start, lit));
        let at = TextPlace {
            line: number - 1,
            column: 0,
        };
        LineWithText::new(at, text.to_string(), spans)
    }
}

const NET: (&str, &str, Lines) = (
    "sync-service",
    "lib/net.ts",
    &[(6, "export async function withRetry<T>(")],
);

struct Stage {
    cx: HeadlessAppContext,
    window: WindowHandle<Workspace>,
    over: AnyWindowHandle,
    palette: Option<Entity<PaletteView>>,
    takod: Arc<FakeTakod>,
    connector: Arc<FakeConnector>,
    root: PathBuf,
    _temporary: TempDir,
}

impl Stage {
    fn open(mode: ThemeMode, look: &Look) -> Stage {
        let temporary = tempfile::tempdir().expect("can't make a temp folder");
        let root = temporary.path().canonicalize();
        let root = root.expect("can't find the temp folder");
        let queue = root.join(REPOS[0]).join(QUEUE);
        let folder = queue.parent().expect("a file has a folder");
        fs::create_dir_all(folder).expect("can't make a sample folder");
        fs::write(&queue, QUEUE_TEXT).expect("can't write a sample file");
        let takod = sample_takod();
        takod.set_settings_file(appearance_setting(mode));
        let folders: Vec<PathBuf> = REPOS.iter().map(|name| root.join(name)).collect();
        let session = SessionSummary {
            session: SessionId(SAMPLE_SESSION.to_string()),
            folders: folders.clone(),
            state: SessionState::Running,
            waits_for: None,
        };
        let has_a_session = look.place != Shown::WithoutASession;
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
        if look.has_unsaved_text {
            stage.type_in(queue);
        }
        if look.place == Shown::Panel {
            stage.open_the_panel();
        } else {
            let mut palette = None;
            stage.change(|workspace, window, cx| {
                workspace.toggle_palette(window, cx);
                palette = workspace.palette().cloned();
            });
            stage.palette = palette;
        }
        stage
    }

    fn type_in(&mut self, path: PathBuf) {
        self.change(|workspace, window, cx| {
            workspace.session_view().update(cx, |view, cx| {
                view.open_file(OpenInEditor { path, at: None }, window, cx)
            })
        });
        self.change(|workspace, window, cx| {
            let editor = workspace.session_view().read(cx).editor().read(cx);
            let text = editor.shown_file().expect("no file is open").text.clone();
            text.update(cx, |text, cx| text.insert("/", window, cx));
        });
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

    fn change(
        &mut self,
        change: impl FnOnce(&mut Workspace, &mut gpui::Window, &mut gpui::Context<Workspace>),
    ) {
        self.cx
            .update(|cx| self.window.update(cx, change))
            .expect("can't change the window");
        self.cx.run_until_parked();
    }

    fn in_the_palette(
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

    fn write(&mut self, text: &str) {
        self.in_the_palette(|palette, window, cx| palette.type_text(text, window, cx));
    }

    fn click_a_switch(&mut self, left: f32) {
        picture_of(&mut self.cx, self.over);
        let position = gpui::point(px(CARD.0 + left), px(CARD.1 + SWITCHES_MIDDLE));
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

    fn send(&mut self, input: PlatformInput) {
        self.cx
            .update_window(self.over, |_, window, cx| window.dispatch_event(input, cx))
            .expect("can't send the input");
        self.cx.run_until_parked();
    }
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut stage = Stage::open(mode, look);
    if look.place != Shown::Palette {
        stage.in_the_palette(PaletteView::search_text);
    }
    for left in look.clicks {
        stage.click_a_switch(*left);
    }
    stage.write(look.typed);
    if !look.files.is_empty() || !look.searching.is_empty() || look.lit != look.typed {
        let found = look.found(&stage.takod, &stage.root);
        stage.takod.tell_text_found(found);
    } else if !look.typed.is_empty() {
        stage.takod.find_text(Vec::new());
    }
    stage.cx.run_until_parked();
    (look.act)(&mut stage);
    picture_of(&mut stage.cx, stage.over)
}

fn render_card(name: &str, height: f32, look: &Look) -> Picture {
    let card = area(
        CARD.0 - BESIDE_THE_CARD,
        CARD.1 - ABOVE_THE_CARD,
        DRAWN_WIDTH,
        height,
    );
    let [light, dark] = [ThemeMode::Light, ThemeMode::Dark]
        .map(|mode| crop(&render_look(mode, look), card, RETINA));
    let folder = output_folder();
    write_png(&light, &folder.join(format!("{name}-light.png")));
    write_png(&dark, &folder.join(format!("{name}-dark.png")));
    light
}

fn preview_look(name: &str, drawn: Area, height: f32, look: &Look) {
    let light = render_card(name, height, look);
    let mockup = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(MOCKUPS)
        .join(MOCKUP);
    let drawn = crop(&read_png(&mockup), drawn, 1.);
    write_png(
        &side_by_side(&drawn, &half_size(&light)),
        &output_folder().join(format!("{name}-side-by-side.png")),
    );
}

fn preview(name: &str, (left, top): (f32, f32), height: f32, look: &Look) {
    preview_look(name, area(left, top, DRAWN_WIDTH, height), height, look);
}

fn results() -> Look {
    Look {
        files: vec![
            NET,
            (REPOS[0], QUEUE, &[]),
            (
                REPOS[0],
                "test/net.test.ts",
                &[(9, "const send = () => withRetry(push, 3)")],
            ),
            (
                REPOS[0],
                "docs/sync.md",
                &[(31, "`withRetry` tries a call three times.")],
            ),
        ],
        ..Look::with_two_files()
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn text_search_screens() {
    preview("148-text-results", (LEFT, 148.), 480., &results());
    let limit = Look {
        files: vec![
            (
                "web",
                "src/api/client.ts",
                &[
                    (1, "import { fetchJson } from './fetch'"),
                    (8, "const reply = await fetch(url, options)"),
                    (19, "return fetchJson<Session[]>('/sessions')"),
                    (27, "await fetch(url, { method: 'DELETE' })"),
                ],
            ),
            (
                "web",
                "src/api/fetch.ts",
                &[
                    (3, "export async function fetchJson<T>(path: string) {"),
                    (4, "const reply = await fetch(base + path)"),
                ],
            ),
        ],
        cut_short: true,
        ..Look::typed("fetch")
    };
    preview("148-text-limit", (RIGHT, 148.), 480., &limit);
    let searching = Look {
        searching: &["web", "api"],
        ..Look::with_two_files()
    };
    preview("148-text-searching", (LEFT, 678.), 390., &searching);
    let cant_read = Look {
        failed: &["api"],
        ..Look::with_two_files()
    };
    preview("148-text-cant-read", (RIGHT, 678.), 390., &cant_read);
    preview("148-text-empty", (LEFT, 1118.), 262., &Look::typed(""));
    preview(
        "148-text-no-match",
        (RIGHT, 1118.),
        262.,
        &Look::typed("withRety"),
    );
    let pattern = Look {
        clicks: &[PATTERN],
        lit: "sleep(",
        files: vec![
            (
                REPOS[0],
                "lib/net.ts",
                &[(15, "await sleep(Math.min(200 * 2 ** i, MAX_DELAY))")],
            ),
            (REPOS[0], "lib/poll.ts", &[(22, "await sleep(interval)")]),
        ],
        ..Look::typed(r"sleep\(.+\)")
    };
    preview("148-text-pattern", (LEFT, 1430.), 326., &pattern);
    let wrong = Look {
        clicks: &[PATTERN],
        ..Look::typed("withRetry(")
    };
    preview("148-text-wrong-pattern", (RIGHT, 1430.), 326., &wrong);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn text_search_screens_with_no_mockup() {
    let in_the_palette = Look {
        place: Shown::Palette,
        cut_short: true,
        ..results()
    };
    render_card("text-in-the-palette", 640., &in_the_palette);
    let in_the_panel = Look {
        place: Shown::Panel,
        ..results()
    };
    render_card("text-in-the-panel", 480., &in_the_panel);
    let without_a_session = Look {
        place: Shown::WithoutASession,
        ..Look::typed("")
    };
    render_card("text-without-a-session", 300., &without_a_session);
    let nothing_yet = Look {
        searching: &REPOS,
        ..Look::typed("withRetry")
    };
    render_card("text-nothing-yet", 300., &nothing_yet);
    let none_and_a_failure = Look {
        failed: &["api"],
        searching: &[],
        lit: "",
        ..Look::typed("withRetry")
    };
    render_card("text-none-and-cant-read", 300., &none_and_a_failure);
    let takod_down = Look {
        act: |stage| {
            stage.connector.reachable.store(false, Ordering::SeqCst);
            stage.takod.close();
            stage.cx.run_until_parked();
        },
        ..results()
    };
    render_card("text-takod-down", 300., &takod_down);
    let failed = Look {
        act: |stage| {
            let error = RpcError::new(tako_protocol::code::INTERNAL_ERROR, "a sample error");
            stage.takod.fail_with(method::FILE_SEARCH_TEXT, error);
            stage.write("fetchJson");
        },
        ..Look::typed("fetch")
    };
    render_card("text-search-fails", 300., &failed);
    let many = Look {
        files: (0..12).map(|_| NET).collect(),
        ..Look::typed("withRetry")
    };
    render_card("text-scrolls", 640., &many);
}
