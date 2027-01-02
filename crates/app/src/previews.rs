use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use gpui::{
    AnyWindowHandle, AppContext, Context, HeadlessAppContext, Render, Window, WindowHandle, px,
    size,
};
use gpui_component::ThemeMode;

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::permission::PermissionId;
use tako_protocol::pull_request::PullRequestEnd;
use tako_protocol::types::{
    GivenTitle, PullRequestsEnded, SessionId, SessionState, SessionSummary, SessionTitle, TitleFrom,
};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use crate::appearance;
use crate::connector::Connector;
use crate::fake_connector::FakeConnector;
use crate::new_session::folder_menu::SelectNext;
use crate::pages::Page;
use crate::palette::view::PaletteView;
use crate::parts::sheet::{self, PartsSheet};
use crate::session_view::Target;
use crate::shell;
use crate::shortcut;
use crate::shortcut::fake::FakeHost;
use crate::shortcut::host::Refusal;
use crate::theme;
use crate::workspace::{Selection, Workspace};

mod agent_catalog;
mod arms_page;
mod bots_page;
mod brain_map;
mod buttons;
mod copy_text;
mod delete_session;
mod diff_story;
mod editor;
mod getting_an_agent;
mod keep_rule;
mod loop_canvas;
mod message_links;
mod model_names;
mod no_folder;
mod no_remote;
mod notes_page;
mod palette_loops;
mod palette_shortcut;
mod palette_stage;
mod permission_files;
mod plain_folder;
mod plan;
mod practice_page;
mod progress_page;
mod pull_request_story;
pub mod pull_requests;
mod rename_session;
mod repo_symbols;
mod repos_page;
pub mod right_pane;
mod schedules_page;
mod settings_page;
mod start_again;
mod terminal;
mod text_search;
mod trust;

const MOCKUPS: &str = "../../design/previews";

struct Picture {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

fn output_folder() -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/previews");
    fs::create_dir_all(&folder).expect("can't make target/previews");
    folder
}

fn headless_app() -> HeadlessAppContext {
    let text_system = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    HeadlessAppContext::with_platform(
        text_system,
        Arc::new(crate::assets::source()),
        gpui_platform::current_headless_renderer,
    )
}

fn render<V: Render + 'static>(
    mode: ThemeMode,
    width: f32,
    height: f32,
    build: impl FnOnce() -> V + 'static,
) -> Picture {
    let mut cx = headless_app();
    cx.update(|cx| {
        gpui_component::init(cx);
        theme::init(cx);
        theme::apply(mode, cx);
    });
    let window = cx
        .open_window(size(px(width), px(height)), |_, cx| cx.new(|_| build()))
        .expect("can't open the headless window");
    cx.run_until_parked();
    picture_of(&mut cx, window.into())
}

fn read_png(path: &Path) -> Picture {
    let decoder = png::Decoder::new(std::io::BufReader::new(
        File::open(path).unwrap_or_else(|error| panic!("can't open {}: {error}", path.display())),
    ));
    let mut reader = decoder.read_info().expect("can't read the PNG header");
    let mut pixels = vec![0; reader.output_buffer_size().expect("PNG too large")];
    let frame = reader.next_frame(&mut pixels).expect("can't read the PNG");
    pixels.truncate(frame.buffer_size());
    let pixels = match frame.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::Rgb => pixels
            .chunks(3)
            .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
            .collect(),
        other => panic!("{} is {other:?}, not RGB or RGBA", path.display()),
    };
    Picture {
        width: frame.width,
        height: frame.height,
        pixels,
    }
}

fn write_png(picture: &Picture, path: &Path) {
    let file = File::create(path)
        .unwrap_or_else(|error| panic!("can't write {}: {error}", path.display()));
    let mut encoder = png::Encoder::new(BufWriter::new(file), picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&picture.pixels))
        .unwrap_or_else(|error| panic!("can't write {}: {error}", path.display()));
    println!("wrote {}", path.display());
}

fn half_size(picture: &Picture) -> Picture {
    let width = picture.width / 2;
    let height = picture.height / 2;
    let source_row = (picture.width * 4) as usize;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height as usize {
        for column in 0..width as usize {
            for channel in 0..4 {
                let at = |dy: usize, dx: usize| {
                    u32::from(
                        picture.pixels
                            [(row * 2 + dy) * source_row + (column * 2 + dx) * 4 + channel],
                    )
                };
                let sum = at(0, 0) + at(0, 1) + at(1, 0) + at(1, 1);
                pixels.push((sum / 4) as u8);
            }
        }
    }
    Picture {
        width,
        height,
        pixels,
    }
}

fn side_by_side(left: &Picture, right: &Picture) -> Picture {
    const GAP: u32 = 24;
    let width = left.width + GAP + right.width;
    let height = left.height.max(right.height);
    let mut pixels = vec![255; (width * height * 4) as usize];
    for (picture, offset) in [(left, 0), (right, left.width + GAP)] {
        let row_bytes = (picture.width * 4) as usize;
        for row in 0..picture.height as usize {
            let from = row * row_bytes;
            let to = (row * width as usize + offset as usize) * 4;
            pixels[to..to + row_bytes].copy_from_slice(&picture.pixels[from..from + row_bytes]);
        }
    }
    Picture {
        width,
        height,
        pixels,
    }
}

fn preview<V: Render + 'static>(
    name: &str,
    mockup: &str,
    width: f32,
    height: f32,
    build: impl Fn() -> V + Clone + 'static,
) {
    let light = render(ThemeMode::Light, width, height, build.clone());
    let dark = render(ThemeMode::Dark, width, height, build);
    write_pictures(name, mockup, &light, &dark, &output_folder());
}

fn write_pictures(name: &str, mockup: &str, light: &Picture, dark: &Picture, folder: &Path) {
    write_png(light, &folder.join(format!("{name}-light.png")));
    write_png(dark, &folder.join(format!("{name}-dark.png")));
    let mockup = read_png(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(MOCKUPS)
            .join(mockup),
    );
    write_png(
        &side_by_side(&mockup, &half_size(light)),
        &folder.join(format!("{name}-side-by-side.png")),
    );
}

pub const SCREEN_WIDTH: f32 = 1440.0;
pub const SCREEN_HEIGHT: f32 = 900.0;
const SAMPLE_HOME: &str = "/Users/example/work";
pub const SAMPLE_SESSION: &str = "retry";

fn sample_folder(name: &str) -> PathBuf {
    Path::new(SAMPLE_HOME).join(name)
}

fn sample_prompt(session: &str) -> Option<&'static str> {
    match session {
        SAMPLE_SESSION => Some("Add retry to sync client"),
        "flaky" => Some("Fix flaky login test"),
        "cache" => Some("Why is the cache cold?"),
        "users" => Some("Rename users table"),
        "eslint" => Some("Bump eslint to v10"),
        _ => None,
    }
}

fn sample_title(session: &str) -> SessionTitle {
    SessionTitle {
        yours: None,
        given: sample_prompt(session).map(|prompt| GivenTitle {
            text: prompt.to_string(),
            from: TitleFrom::Prompt,
        }),
    }
}

fn sample_summary(id: &str, folders: &[&str], state: SessionState) -> SessionSummary {
    SessionSummary {
        session: SessionId(id.to_string()),
        title: sample_title(id),
        folders: folders.iter().map(|name| sample_folder(name)).collect(),
        scratch: None,
        state,
        waits_for: None,
        pull_requests_ended: None,
    }
}

pub fn sample_arm(arm: &str, agent: &str, in_turn: bool) -> Value {
    json!({
        "arm": arm,
        "agent": agent,
        "repo": "github.com/example/sync-service",
        "worktree": format!("{SAMPLE_HOME}/.tako/worktrees/sync-service/{arm}"),
        "branch": format!("tako/retry/{arm}"),
        "state": "running",
        "mode": {"arm": arm, "mode": "ask", "grayed_out": [], "reason": null},
        "model": {
            "arm": arm,
            "agent": agent,
            "model": "Sonnet 5.5",
            "effort": "low",
            "from": "arm",
            "reason": null,
            "grayed_out": [],
        },
        "paused": null,
        "in_turn": in_turn,
    })
}

fn sample_agent(name: &str, shown_name: &str) -> Value {
    json!({
        "name": name,
        "shown_name": shown_name,
        "source": "shipped",
        "state": "ready",
        "reason": null,
        "version": "1.0.0",
        "modes": ["ask"],
        "models": [],
        "grayed_out_models": [],
        "efforts": [],
        "attach": {
            "command": "claude",
            "on_path": true,
            "note": "Claude Code may ask once per repo whether you trust it. Pick Yes.",
        },
    })
}

fn merged_yesterday(summary: SessionSummary) -> SessionSummary {
    let yesterday = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24);
    SessionSummary {
        pull_requests_ended: Some(PullRequestsEnded {
            how: PullRequestEnd::Merged,
            at: Some(yesterday.to_string()),
        }),
        ..summary
    }
}

pub fn sample_takod() -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![
        sample_summary(
            SAMPLE_SESSION,
            &["sync-service", "web"],
            SessionState::NeedsYou,
        ),
        sample_summary("flaky", &["web"], SessionState::Running),
        sample_summary("cache", &["api", "sync-service"], SessionState::Running),
        sample_summary("users", &["api"], SessionState::Done),
        merged_yesterday(sample_summary("eslint", &["web"], SessionState::Done)),
    ]);
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": [sample_folder("sync-service"), sample_folder("web")],
            "repos": [],
            "mode": "ask",
            "model": null,
            "arms": [
                sample_arm("reader", "claude-code", false),
                sample_arm("writer", "codex", true),
                sample_arm("tester", "claude-code", false),
            ],
        }),
    );
    takod.set_reply(method::REPO_BRANCH, json!({"branch": "main"}));
    takod.set_reply(
        method::REPO_LIST,
        json!({
            "repos": [
                {"repo": "github.com/acme/sync-service", "folders": [sample_folder("sync-service")]},
                {"repo": "github.com/acme/web", "folders": [sample_folder("web")]},
                {"repo": "github.com/acme/api", "folders": [sample_folder("api")]},
                {"repo": "github.com/acme/infra", "folders": [sample_folder("infra")]},
            ],
            "last_used": sample_last_used(),
        }),
    );
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [
            sample_agent("claude-code", "Claude Code"),
            sample_agent("codex", "Codex"),
        ]}),
    );
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": [
            {
                "sessionUpdate": "user_message_chunk",
                "content": {"type": "text", "text": "Add retry with backoff to the sync client. Don't send a write twice."},
            },
            {
                "sessionUpdate": "tool_call",
                "toolCallId": "call-1",
                "title": "Read lib/net.ts",
                "kind": "read",
                "status": "completed",
            },
            {
                "sessionUpdate": "agent_message_chunk",
                "content": {"type": "text", "text": "The Reader looked in both repos. It found a helper in sync-service you can reuse: `withRetry()` in lib/net.ts. The Writer adds it there first."},
            },
        ]}),
    );
    takod
}

const SAMPLE_ASKED_SESSION: &str = "infra";

fn asked_takod(log: &str) -> Arc<FakeTakod> {
    let takod = sample_takod();
    let lines = log.lines().count();
    let text = format!(
        "**The schedule “Weekly stale branches” failed.** Please find the cause and fix it.\n\n\
         What failed: scripts/stale-branches.ts, on Mon 14 Dec 2026 at 09:00\n\
         Command: ts-node scripts/stale-branches.ts, exit code 1 after 4s\n\
         Error: infra: remote rejected (auth)\n\
         Folder: ~/code/infra · repo infra · branch main\n\
         Files: scripts/stale-branches.ts, .env\n\
         Steps before: the runs on 7 Dec and 30 Nov passed. The script hasn't changed since.\n\
         Versions: tako 0.4.0 · Claude Code 2.1.0 · macOS 26.1\n\n\
         Log (last {lines} lines):\n```text\n{log}\n```\n"
    );
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_ASKED_SESSION,
            "folders": [sample_folder("infra")],
            "repos": [],
            "mode": "ask",
            "model": {"agent": "claude-code", "name": "Sonnet 5.5", "effort": "medium"},
            "arms": [],
            "first_message": {"text": text, "removed": 1},
        }),
    );
    takod
}

fn asked_with_a_short_log() -> Arc<FakeTakod> {
    asked_takod(
        "$ ts-node scripts/stale-branches.ts\nfetching 4 repos…\nGIT_TOKEN=[REDACTED]\nerror: infra: remote rejected (auth)\nexit 1",
    )
}

const SAMPLE_LONG_LOG: [&str; 40] = [
    "$ ts-node scripts/stale-branches.ts",
    "fetching 4 repos…",
    "sync-service: 21 branches",
    "sync-service: feat/old-retry is 120 days old",
    "sync-service: delete feat/old-retry, ok",
    "sync-service: try/queue is 96 days old",
    "sync-service: delete try/queue, ok",
    "sync-service: fix/typo is 93 days old",
    "sync-service: delete fix/typo, ok",
    "sync-service: done, 3 deleted",
    "api: 32 branches",
    "api: feat/old-login is 210 days old",
    "api: delete feat/old-login, ok",
    "api: try/cache is 180 days old",
    "api: delete try/cache, ok",
    "api: fix/users-index is 133 days old",
    "api: delete fix/users-index, ok",
    "api: chore/node-20 is 110 days old",
    "api: delete chore/node-20, ok",
    "api: try/rate-limit is 104 days old",
    "api: delete try/rate-limit, ok",
    "api: docs/errors is 92 days old",
    "api: delete docs/errors, ok",
    "api: try/jobs is 91 days old",
    "api: done, 6 deleted",
    "web: 17 branches",
    "web: try/new-banner is 101 days old",
    "web: delete try/new-banner, ok",
    "web: chore/eslint-9 is 88 days old",
    "web: delete chore/eslint-9, ok",
    "web: done, 2 deleted",
    "infra: 14 branches",
    "infra: fix/old-alerts is 97 days old",
    "infra: try/arm-runners is 91 days old",
    "infra: delete fix/old-alerts",
    "GIT_TOKEN=[REDACTED]",
    "retry 1 of 1 after 2s",
    "error: infra: remote rejected (auth)",
    "done: 3 of 4 repos, 1 failed",
    "exit 1",
];

fn asked_with_a_long_log() -> Arc<FakeTakod> {
    asked_takod(&SAMPLE_LONG_LOG.join("\n"))
}

const SAMPLE_FIRST_MESSAGE: &str = "Add retry with backoff to the sync client.";

fn asked_session() -> Selection {
    Selection::Session(SessionId(SAMPLE_ASKED_SESSION.to_string()))
}

fn appearance_setting(mode: ThemeMode) -> serde_json::Map<String, Value> {
    let appearance = if mode.is_dark() { "dark" } else { "light" };
    serde_json::Map::from_iter([(appearance::SETTING.to_string(), json!(appearance))])
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Prompted {
    No,
    Asking,
    AlwaysAllow,
}

const SAMPLE_ASKER: &str = "tester";
const SAMPLE_PERMISSION: &str = "p1";

#[derive(Clone, Copy)]
struct AskedCommand {
    line: &'static str,
    rule: &'static str,
}

const PNPM_TEST: AskedCommand = AskedCommand {
    line: "pnpm test sync",
    rule: "run(pnpm test *)",
};

const HIDDEN_CHARACTERS: AskedCommand = AskedCommand {
    line: "pnpm\u{200b} test sync \\\n\t--name 'é 字 한 😀 👨\u{200d}👩\u{200d}👧 ❤\u{fe0f}'\necho \u{202e}done\u{3164}",
    rule: "run(pnpm\u{200b} test *)",
};

fn sample_asked(command: AskedCommand) -> Value {
    json!({
        "permission": SAMPLE_PERMISSION,
        "session": SAMPLE_SESSION,
        "arm": SAMPLE_ASKER,
        "tool_call": {
            "toolCallId": "call-2",
            "title": command.line,
            "kind": "execute",
            "rawInput": {"command": command.line},
        },
        "options": [
            {"optionId": "allow", "name": "Allow", "kind": "allow_once"},
            {"optionId": "reject", "name": "Reject", "kind": "reject_once"},
        ],
        "suggested": [command.rule],
        "repo_folder": sample_folder("sync-service"),
    })
}

#[derive(Clone)]
struct Screen {
    takod: fn() -> Arc<FakeTakod>,
    selection: Selection,
    card: Option<&'static str>,
    prompted: Prompted,
    asked: fn() -> Value,
    opens_log: bool,
    palette: Option<&'static str>,
    palette_state: PaletteState,
    typed: &'static str,
    folder_menu: Option<&'static [&'static str]>,
    rows_down: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PaletteState {
    Open,
    FolderGone,
    TakodDown,
    ListsLoops,
    ListsFolders(&'static str),
    PickedTheFolder(&'static str),
    ShortcutRefused(Refusal),
}

impl Screen {
    fn of(selection: Selection) -> Screen {
        Screen {
            takod: sample_takod,
            selection,
            card: None,
            prompted: Prompted::No,
            asked: || sample_asked(PNPM_TEST),
            opens_log: false,
            palette: None,
            palette_state: PaletteState::Open,
            typed: "",
            folder_menu: None,
            rows_down: 0,
        }
    }

    fn session() -> Screen {
        Screen::of(Selection::Session(SessionId(SAMPLE_SESSION.to_string())))
    }
}

fn render_workspace(mode: ThemeMode, screen: Screen) -> Picture {
    let mut cx = headless_app();
    let takod = (screen.takod)();
    takod.set_settings_file(appearance_setting(mode));
    let connector = Arc::new(FakeConnector::new(takod.clone(), true));
    if let PaletteState::ShortcutRefused(refusal) = screen.palette_state {
        refuse_the_shortcut(refusal, &mut cx);
    }
    let window = open_workspace(connector.clone(), &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        workspace.select(screen.selection, cx)
    });
    if let Some(arm) = screen.card {
        open_the_card_of(arm, window, &mut cx);
    }
    if screen.prompted != Prompted::No {
        ask_for_permission(screen.prompted, (screen.asked)(), &takod, window, &mut cx);
    }
    if screen.opens_log {
        change_workspace(window, &mut cx, |workspace, _, cx| {
            workspace
                .session_view()
                .update(cx, |view, cx| view.toggle_log(cx))
        });
    }
    if !screen.typed.is_empty() {
        change_workspace(window, &mut cx, |workspace, window, cx| {
            workspace
                .new_session_view()
                .update(cx, |view, cx| view.type_text(screen.typed, window, cx))
        });
    }
    if let Some(more_folders) = screen.folder_menu {
        open_the_folder_menu(more_folders, screen.rows_down, window, &mut cx);
    }
    if let Some(text) = screen.palette {
        if screen.palette_state == PaletteState::TakodDown {
            connector.reachable.store(false, Ordering::SeqCst);
            takod.close();
            cx.run_until_parked();
        }
        open_palette_with(text, window, &mut cx);
        bring_the_palette_to(screen.palette_state, &takod, window, &mut cx);
    }
    picture_of(&mut cx, window.into())
}

fn refuse_the_shortcut(refusal: Refusal, cx: &mut HeadlessAppContext) {
    let host = Rc::new(FakeHost::default());
    host.refuses.set(Some(refusal));
    cx.update(|cx| shortcut::start(host, cx));
}

fn open_workspace(
    connector: Arc<dyn Connector>,
    cx: &mut HeadlessAppContext,
) -> WindowHandle<Workspace> {
    open_workspace_of(SCREEN_WIDTH, SCREEN_HEIGHT, connector, cx)
}

fn open_workspace_of(
    width: f32,
    height: f32,
    connector: Arc<dyn Connector>,
    cx: &mut HeadlessAppContext,
) -> WindowHandle<Workspace> {
    cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
    cx.run_until_parked();
    let window = cx
        .open_window(size(px(width), px(height)), |window, cx| {
            let connection = shell::connection(cx);
            cx.new(|cx| Workspace::new(connection, window, cx))
        })
        .expect("can't open the headless window");
    cx.run_until_parked();
    window
}

fn change_workspace(
    window: WindowHandle<Workspace>,
    cx: &mut HeadlessAppContext,
    change: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>),
) {
    cx.update(|cx| window.update(cx, change))
        .expect("can't change the workspace");
    cx.run_until_parked();
}

fn change_palette(
    workspace: &Workspace,
    cx: &mut Context<Workspace>,
    change: impl FnOnce(&mut PaletteView, &mut Context<PaletteView>),
) {
    if let Some(palette) = workspace.palette() {
        palette.update(cx, change);
    }
}

fn open_the_card_of(
    arm: &'static str,
    window: WindowHandle<Workspace>,
    cx: &mut HeadlessAppContext,
) {
    let arm = ArmId(arm.to_string());
    change_workspace(window, cx, |workspace, _, cx| {
        workspace
            .session_view()
            .update(cx, |view, cx| view.set_card(Some(arm), cx))
    });
}

fn ask_for_permission(
    prompted: Prompted,
    asked: Value,
    takod: &FakeTakod,
    window: WindowHandle<Workspace>,
    cx: &mut HeadlessAppContext,
) {
    let asker = asked["arm"].as_str().unwrap_or_default().to_string();
    takod.notify_app(method::PERMISSION_ASKED, Some(asked));
    cx.run_until_parked();
    change_workspace(window, cx, |workspace, window, cx| {
        workspace.session_view().update(cx, |view, cx| {
            view.pick(Target::Arm(ArmId(asker)), cx);
            if prompted == Prompted::AlwaysAllow {
                view.open_rule_editor(PermissionId(SAMPLE_PERMISSION.to_string()), window, cx);
            }
        })
    });
}

fn open_the_folder_menu(
    more_folders: &[&str],
    rows_down: usize,
    window: WindowHandle<Workspace>,
    cx: &mut HeadlessAppContext,
) {
    change_workspace(window, cx, |workspace, window, cx| {
        workspace.new_session_view().update(cx, |view, cx| {
            for name in more_folders {
                view.toggle_folder(&sample_folder(name), cx);
            }
            view.open_menu(window, cx);
        })
    });
    for _ in 0..rows_down {
        change_workspace(window, cx, |_, window, cx| {
            window.dispatch_action(Box::new(SelectNext), cx)
        });
    }
}

fn bring_the_palette_to(
    state: PaletteState,
    takod: &FakeTakod,
    window: WindowHandle<Workspace>,
    cx: &mut HeadlessAppContext,
) {
    match state {
        PaletteState::Open | PaletteState::TakodDown | PaletteState::ShortcutRefused(_) => {}
        PaletteState::FolderGone => {
            let gone = RpcError::bad_folder(&sample_folder("sync-service"));
            takod.fail_with(method::SESSION_OPEN, gone);
            change_workspace(window, cx, |workspace, window, cx| {
                change_palette(workspace, cx, |palette, cx| palette.pick(window, cx));
            });
        }
        PaletteState::ListsLoops => {
            change_workspace(window, cx, |workspace, window, cx| {
                change_palette(workspace, cx, |palette, cx| {
                    palette.change_chips(window, cx)
                });
            });
        }
        PaletteState::ListsFolders(name) | PaletteState::PickedTheFolder(name) => {
            change_workspace(window, cx, |workspace, window, cx| {
                change_palette(workspace, cx, |palette, cx| {
                    palette.open_folder_list(window, cx);
                    palette.type_text(name, window, cx);
                    if matches!(state, PaletteState::PickedTheFolder(_)) {
                        palette.pick(window, cx);
                    }
                });
            });
        }
    }
}

fn picture_of(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> Picture {
    let image = cx
        .capture_screenshot(window)
        .expect("can't render the window");
    Picture {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    }
}

fn open_palette_with(
    text: &'static str,
    window: WindowHandle<Workspace>,
    cx: &mut HeadlessAppContext,
) {
    change_workspace(window, cx, |workspace, window, cx| {
        workspace.toggle_palette(window, cx);
        change_palette(workspace, cx, |palette, cx| {
            palette.type_text(text, window, cx)
        });
    });
}

fn render_both(name: &str, screen: Screen) -> Picture {
    let folder = output_folder();
    let light = render_workspace(ThemeMode::Light, screen.clone());
    let dark = render_workspace(ThemeMode::Dark, screen);
    write_png(&light, &folder.join(format!("{name}-light.png")));
    write_png(&dark, &folder.join(format!("{name}-dark.png")));
    light
}

fn preview_screen(name: &str, mockup: &str, screen: Screen) {
    let folder = output_folder();
    let light = render_both(name, screen);
    let mockup = read_png(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(MOCKUPS)
            .join(mockup),
    );
    write_png(
        &side_by_side(&mockup, &half_size(&light)),
        &folder.join(format!("{name}-side-by-side.png")),
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn workspace_screen() {
    preview_screen(
        "1-workspace",
        "ship-a-feature/1-workspace.png",
        Screen {
            takod: plan::while_arms_work,
            card: Some("writer"),
            ..Screen::session()
        },
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn permission_prompt_screen() {
    preview_screen(
        "37-permission-prompt",
        "ship-a-feature/37-permission-prompt.png",
        Screen {
            prompted: Prompted::Asking,
            ..Screen::session()
        },
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn always_allow_screen() {
    preview_screen(
        "38-always-allow",
        "ship-a-feature/38-always-allow.png",
        Screen {
            prompted: Prompted::AlwaysAllow,
            ..Screen::session()
        },
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn hidden_characters_in_a_prompt_screens() {
    for (name, mockup, prompted) in [
        (
            "37-hidden-characters",
            "37-permission-prompt",
            Prompted::Asking,
        ),
        (
            "38-hidden-characters",
            "38-always-allow",
            Prompted::AlwaysAllow,
        ),
    ] {
        preview_screen(
            name,
            &format!("ship-a-feature/{mockup}.png"),
            Screen {
                prompted,
                asked: || sample_asked(HIDDEN_CHARACTERS),
                ..Screen::session()
            },
        );
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn new_session_screen() {
    preview_screen(
        "8-new-session",
        "ship-a-feature/8-new-session.png",
        Screen::of(Selection::Home),
    );
    preview_screen(
        "8-new-session-folder-menu",
        "ship-a-feature/8-new-session.png",
        Screen {
            folder_menu: Some(&[]),
            ..Screen::of(Selection::Home)
        },
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn folder_menu_screen() {
    preview_screen(
        "110-folder-menu",
        "ship-a-feature/110-folder-menu.png",
        Screen {
            folder_menu: Some(&["web"]),
            ..Screen::of(Selection::Home)
        },
    );
    render_both(
        "110-folder-menu-same-names",
        Screen {
            takod: takod_with_two_folders_named_api,
            folder_menu: Some(&[]),
            ..Screen::of(Selection::Home)
        },
    );
    render_both(
        "110-folder-menu-none-checked",
        Screen {
            folder_menu: Some(&["sync-service"]),
            ..Screen::of(Selection::Home)
        },
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn folder_menu_row_screens() {
    let rows = [
        ("checked", 1),
        ("not-checked", 2),
        ("choose-another-folder", 4),
    ];
    for (name, rows_down) in rows {
        preview_screen(
            &format!("123-folder-menu-row-{name}"),
            "ship-a-feature/123-folder-menu-row.png",
            Screen {
                folder_menu: Some(&["web"]),
                rows_down,
                ..Screen::of(Selection::Home)
            },
        );
    }
}

fn takod_with_two_folders_named_api() -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_reply(
        method::REPO_LIST,
        json!({
            "repos": [
                {"repo": "github.com/acme/sync-service", "folders": [sample_folder("sync-service")]},
                {"repo": "github.com/acme/api", "folders": ["/Users/example/repos/api", "/Users/example/old/api"]},
            ],
            "last_used": sample_last_used(),
        }),
    );
    takod
}

fn sample_last_used() -> Value {
    let days_ago = |days: i64| jiff::Timestamp::now().as_second() - days * 86_400;
    json!({
        sample_folder("sync-service").to_string_lossy(): days_ago(0) + 1,
        sample_folder("web").to_string_lossy(): days_ago(0),
        sample_folder("api").to_string_lossy(): days_ago(2),
        sample_folder("infra").to_string_lossy(): days_ago(8),
    })
}

fn takod_with_no_sessions() -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_sessions(Vec::new());
    takod.set_reply(method::REPO_LIST, json!({"repos": []}));
    takod
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn new_session_with_no_folder_screen() {
    preview_screen(
        "109-new-session-no-folder",
        "ship-a-feature/109-new-session-no-folder.png",
        Screen {
            takod: takod_with_no_sessions,
            typed: SAMPLE_FIRST_MESSAGE,
            ..Screen::of(Selection::Home)
        },
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn ask_an_agent_screen() {
    preview_screen(
        "23-ask-an-agent",
        "fix-an-error/23-ask-an-agent.png",
        Screen {
            takod: asked_with_a_short_log,
            ..Screen::of(asked_session())
        },
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn long_log_screens() {
    let folded = Screen {
        takod: asked_with_a_long_log,
        ..Screen::of(asked_session())
    };
    let opened = Screen {
        opens_log: true,
        ..folded.clone()
    };
    preview_screen(
        "39-long-log-folded",
        "fix-an-error/39-long-log-folded.png",
        folded,
    );
    preview_screen(
        "40-long-log-opened",
        "fix-an-error/40-long-log-opened.png",
        opened,
    );
}

const SAMPLE_TASK: &str = "login sometimes fails on the first try";

fn preview_palette(name: &str, text: &'static str, palette_state: PaletteState) {
    preview_screen(
        name,
        &format!("scale/{name}.png"),
        Screen {
            palette: Some(text),
            palette_state,
            ..Screen::session()
        },
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn palette_screens() {
    preview_palette("6-palette", SAMPLE_TASK, PaletteState::Open);
    preview_palette("43-palette-empty", "", PaletteState::Open);
    preview_palette("45-palette-error", SAMPLE_TASK, PaletteState::FolderGone);
    preview_palette("47-palette-takod-down", "sync", PaletteState::TakodDown);
}

fn sample_found(files: &[(&str, &str)], failed: &[&str]) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|(folder, path)| {
            json!({
                "folder": sample_folder(folder),
                "path": path,
                "repo": format!("github.com/acme/{folder}"),
            })
        })
        .collect();
    let failed: Vec<PathBuf> = failed.iter().map(|name| sample_folder(name)).collect();
    json!({"files": files, "failed": failed, "cut_short": []})
}

const CLIENT_FILES: [(&str, &str); 2] = [
    ("sync-service", "src/sync/client.ts"),
    ("sync-service", "src/sync/client.test.ts"),
];

fn takod_that_finds_files() -> Arc<FakeTakod> {
    let takod = sample_takod();
    let files = [
        ("web", "src/App.tsx"),
        ("web", "src/app/routes.tsx"),
        ("sync-service", "src/sync/append.ts"),
    ];
    takod.set_reply(method::FILE_FIND, sample_found(&files, &[]));
    takod
}

fn takod_that_cant_read_a_folder() -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_reply(method::FILE_FIND, sample_found(&CLIENT_FILES, &["web"]));
    takod
}

fn takod_with_a_large_folder() -> Arc<FakeTakod> {
    let takod = sample_takod();
    let mut found = sample_found(&CLIENT_FILES, &[]);
    found["cut_short"] = json!([sample_folder("web")]);
    takod.set_reply(method::FILE_FIND, found);
    takod
}

fn takod_with_large_folders_and_one_it_cant_read() -> Arc<FakeTakod> {
    let takod = sample_takod();
    let mut found = sample_found(&CLIENT_FILES, &["api"]);
    found["cut_short"] = json!([sample_folder("sync-service"), sample_folder("web")]);
    takod.set_reply(method::FILE_FIND, found);
    takod
}

fn takod_that_still_walks_the_files() -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.close_on(method::FILE_FIND);
    takod
}

fn takod_that_cant_search_files() -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.time_out_on(method::FILE_FIND);
    takod
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn palette_files_screens() {
    let palette = |takod, text| Screen {
        takod,
        palette: Some(text),
        ..Screen::session()
    };
    preview_screen(
        "44-palette-actions-files",
        "scale/44-palette-actions-files.png",
        palette(takod_that_finds_files, "app"),
    );
    preview_screen(
        "46-palette-files-error",
        "scale/46-palette-files-error.png",
        palette(takod_that_cant_read_a_folder, "client"),
    );
    preview_screen(
        "193-palette-large-folder",
        "scale/193-palette-large-folder.png",
        palette(takod_with_a_large_folder, "client"),
    );
    render_both(
        "193-palette-several-folders",
        palette(takod_with_large_folders_and_one_it_cant_read, "client"),
    );
    render_both(
        "palette-finding-files",
        palette(takod_that_still_walks_the_files, "app"),
    );
    render_both(
        "palette-cant-search-files",
        palette(takod_that_cant_search_files, "app"),
    );
}

fn takod_with_an_idle_session() -> Arc<FakeTakod> {
    let takod = sample_takod();
    let mut agent = sample_agent("claude-code", "Claude Code");
    agent["modes"] = json!(["ask", "accept_edits"]);
    takod.set_reply(method::AGENT_LIST, json!({"agents": [agent]}));
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": [sample_folder("sync-service")],
            "repos": [],
            "mode": "ask",
            "model": null,
            "arms": [],
        }),
    );
    takod
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn palette_gray_action_screens() {
    let palette = |text| Screen {
        takod: takod_with_an_idle_session,
        palette: Some(text),
        ..Screen::session()
    };
    let states = [
        ("no-arm", palette("stop all arms")),
        (
            "no-session",
            Screen {
                selection: Selection::Page(Page::Notes),
                ..palette("add a folder")
            },
        ),
        ("mode", palette("read only")),
        ("another-action", palette("stop all")),
    ];
    for (name, screen) in states {
        render_both(&format!("111-palette-{name}"), screen);
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn palette_folder_screens() {
    let folders = |palette_state| Screen {
        palette: Some(SAMPLE_TASK),
        palette_state,
        ..Screen::session()
    };
    preview_screen(
        "93-palette-pick-folder",
        "scale/93-palette-pick-folder.png",
        folders(PaletteState::ListsFolders("")),
    );
    render_both(
        "94-palette-folder-filtered",
        folders(PaletteState::ListsFolders("we")),
    );
    render_both(
        "94-palette-folder-no-match",
        folders(PaletteState::ListsFolders("mobile")),
    );
    render_both(
        "94-palette-folder-picked",
        folders(PaletteState::PickedTheFolder("web")),
    );
    render_both(
        "94-palette-no-session",
        Screen {
            takod: FakeTakod::new,
            palette: Some(SAMPLE_TASK),
            ..Screen::of(Selection::Home)
        },
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn parts_sheet() {
    preview(
        "parts",
        "shared/parts.png",
        sheet::WIDTH,
        sheet::HEIGHT,
        || PartsSheet,
    );
}

#[test]
#[ignore = "needs macOS's text system: run with make previews"]
fn the_bundled_fonts_load() {
    let mut cx = headless_app();
    let names = cx.update(|cx| {
        theme::init(cx);
        cx.text_system().all_font_names()
    });
    for font in [
        theme::fonts::DEFAULT_UI_FONT,
        theme::fonts::DEFAULT_MONO_FONT,
    ] {
        assert!(names.iter().any(|name| name == font), "{font} isn't loaded");
    }
}
