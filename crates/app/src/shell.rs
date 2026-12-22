use std::rc::Rc;
use std::sync::Arc;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{
    App, AppContext, AsyncApp, Bounds, Entity, Global, PromptLevel, Task, TitlebarOptions,
    WindowBounds, WindowHandle, WindowOptions, point, px, size,
};
use gpui_kit_assets::IconName;
use tako_platform::quit_event;
use tako_protocol::types::{RunningTerminal, SessionId};

use crate::actions::{CloseWindow, InstallCli, Quit, StopAllAndQuit};
use crate::connection::{Connection, ConnectionEvent};
use crate::connector::Connector;
use crate::editor::question::Leaving;
use crate::install_cli::{self, InstallError, Installed};
use crate::palette::registry::{PaletteAction, When};
use crate::workspace::{Selection, Workspace};
use crate::{actions, appearance, bundle, menus, sessions, theme};

const RESTART: &str = "Restart";
const NOT_NOW: &str = "Not now";
const OK: &str = "OK";
const SMALLEST_WIDTH: f32 = 900.;

pub const PALETTE_ACTIONS: &[PaletteAction] = &[
    PaletteAction {
        name: "Close window",
        keywords: &[],
        icon: IconName::X,
        when: When::Always,
        action: || Box::new(CloseWindow),
    },
    PaletteAction {
        name: "Install the tako command",
        keywords: &["CLI", "terminal"],
        icon: IconName::SquareTerminal,
        when: When::Always,
        action: || Box::new(InstallCli),
    },
    PaletteAction {
        name: "Quit tako",
        keywords: &["exit"],
        icon: IconName::LogOut,
        when: When::Always,
        action: || Box::new(Quit),
    },
    PaletteAction {
        name: "Stop all and quit",
        keywords: &["exit"],
        icon: IconName::LogOut,
        when: When::Always,
        action: || Box::new(StopAllAndQuit),
    },
];

pub type QuitApp = Rc<dyn Fn(&mut App)>;

struct Shell {
    connection: Entity<Connection>,
    window: Option<WindowHandle<Workspace>>,
    quit: QuitApp,
}

impl Global for Shell {}

pub fn start(connector: Arc<dyn Connector>, quit: QuitApp, cx: &mut App) {
    set_up(connector, quit, cx);
    show_window(cx);
}

pub fn start_in_background(connector: Arc<dyn Connector>, quit: QuitApp, cx: &mut App) {
    set_up(connector, quit, cx);
    let options = WindowOptions {
        focus: false,
        ..window_options(cx)
    };
    open_window_with(options, cx).detach();
}

pub fn set_up(connector: Arc<dyn Connector>, quit: QuitApp, cx: &mut App) {
    gpui_component::init(cx);
    theme::init(cx);
    appearance::init(cx);
    actions::register(cx);
    menus::set(cx);
    let connection = cx.new(|cx| Connection::new(connector, cx));
    cx.subscribe(&connection, |_, event, cx| {
        on_connection_event(event.clone(), cx)
    })
    .detach();
    cx.set_global(Shell {
        connection,
        window: None,
        quit,
    });
}

pub fn connection(cx: &App) -> Entity<Connection> {
    cx.global::<Shell>().connection.clone()
}

pub fn show_window(cx: &mut App) {
    let window = main_window(cx);
    cx.spawn(async move |cx| {
        if let Some(window) = window.await {
            activate(window, cx);
        }
    })
    .detach();
}

pub fn toggle_palette(cx: &mut App) {
    cx.defer(|cx| match window(cx) {
        Some(window) => toggle_palette_in(window, cx),
        None => {
            let opening = open_window(cx);
            cx.spawn(async move |cx| {
                if let Some(window) = opening.await {
                    cx.update(|cx| toggle_palette_in(window, cx));
                }
            })
            .detach();
        }
    });
}

fn toggle_palette_in(window: WindowHandle<Workspace>, cx: &mut App) {
    window
        .update(cx, |workspace, window, cx| {
            workspace.toggle_palette(window, cx)
        })
        .ok();
}

pub fn quit(cx: &mut App) {
    leave(Leaving::App, quit_now, cx);
}

pub fn stop_all_and_quit(cx: &mut App) {
    leave(Leaving::AppAndArms, stop_all_then_quit, cx);
}

pub fn ask_before_macos_quits_tako(cx: &mut App) {
    let (send, mut asked) = mpsc::unbounded();
    quit_event::when_quit_is_asked(move || {
        send.unbounded_send(()).ok();
    });
    cx.spawn(async move |cx| {
        while asked.next().await.is_some() {
            cx.update(quit);
        }
    })
    .detach();
}

fn leave(leaving: Leaving, with_no_window: fn(&mut App), cx: &mut App) {
    cx.defer(move |cx| match window(cx) {
        Some(window) => {
            window
                .update(cx, |workspace, window, cx| {
                    workspace.leave(leaving, window, cx)
                })
                .ok();
        }
        None => with_no_window(cx),
    });
}

pub fn quit_now(cx: &mut App) {
    let quit = Rc::clone(&cx.global::<Shell>().quit);
    quit(cx);
}

pub fn stop_all_then_quit(cx: &mut App) {
    let stopping = connection(cx).update(cx, |connection, cx| connection.stop_all(cx));
    cx.spawn(async move |cx| {
        if let Err(error) = stopping.await {
            eprintln!("tako-app: Stop all failed: {error}");
        }
        cx.update(quit);
    })
    .detach();
}

pub fn install_cli(cx: &mut App) {
    let app_bundle = bundle::app_bundle();
    let installing =
        cx.background_spawn(async move { install_cli::install(app_bundle.as_deref()) });
    cx.spawn(async move |cx| {
        let installed = installing.await;
        if let Some((level, message, detail)) = install_message(&installed) {
            tell(level, message, detail, cx).await;
        }
    })
    .detach();
}

pub fn open_window(cx: &mut App) -> Task<Option<WindowHandle<Workspace>>> {
    let options = window_options(cx);
    open_window_with(options, cx)
}

pub fn open_hidden_window(cx: &mut App) -> Task<Option<WindowHandle<Workspace>>> {
    let options = WindowOptions {
        show: false,
        focus: false,
        ..window_options(cx)
    };
    open_window_with(options, cx)
}

fn open_window_with(options: WindowOptions, cx: &mut App) -> Task<Option<WindowHandle<Workspace>>> {
    let connection = connection(cx);
    let opening = cx.open_window(options, move |window, cx| {
        cx.new(|cx| Workspace::new(connection, window, cx))
    });
    cx.spawn(async move |cx| {
        let window = opening.await.ok()?;
        cx.update(|cx| cx.global_mut::<Shell>().window = Some(window));
        Some(window)
    })
}

pub fn main_window(cx: &mut App) -> Task<Option<WindowHandle<Workspace>>> {
    match window(cx) {
        Some(window) => Task::ready(Some(window)),
        None => open_window(cx),
    }
}

pub fn window(cx: &App) -> Option<WindowHandle<Workspace>> {
    let window = cx.global::<Shell>().window?;
    let is_open = cx
        .windows()
        .iter()
        .any(|open| open.window_id() == window.window_id());
    is_open.then_some(window)
}

pub fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1200.), px(800.)),
            cx,
        ))),
        window_min_size: Some(size(px(SMALLEST_WIDTH), px(0.))),
        titlebar: Some(TitlebarOptions {
            title: Some("tako".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(16.), px(16.))),
        }),
        ..Default::default()
    }
}

fn on_connection_event(event: ConnectionEvent, cx: &mut App) {
    match event {
        ConnectionEvent::ShowSession { request, session } => show_session(request, session, cx),
        ConnectionEvent::AskToRestart(terminals) => ask_to_restart(terminals, cx),
    }
}

fn show_session(request: u64, session: SessionId, cx: &mut App) {
    let window = main_window(cx);
    cx.spawn(async move |cx| {
        let Some(window) = window.await else {
            return;
        };
        let shown = window.update(cx, |workspace, _, cx| {
            workspace.select(Selection::Session(session), cx)
        });
        activate(window, cx);
        if shown.is_ok() {
            cx.update(|cx| {
                connection(cx).update(cx, |connection, cx| connection.respond_shown(request, cx))
            });
        }
    })
    .detach();
}

fn ask_to_restart(terminals: Vec<RunningTerminal>, cx: &mut App) {
    let shells = sessions::shell_list(&terminals, connection(cx).read(cx).sessions());
    let detail = format!("These shells will end:\n{shells}");
    cx.spawn(async move |cx| {
        let answer = ask(
            PromptLevel::Warning,
            "Restart takod?",
            Some(detail),
            &[RESTART, NOT_NOW],
            cx,
        )
        .await;
        cx.update(|cx| {
            connection(cx).update(cx, |connection, cx| match answer {
                Some(0) => connection.restart(cx),
                _ => connection.postpone_restart(cx),
            })
        });
    })
    .detach();
}

async fn tell(level: PromptLevel, message: String, detail: Option<String>, cx: &mut AsyncApp) {
    ask(level, &message, detail, &[OK], cx).await;
}

async fn ask(
    level: PromptLevel,
    message: &str,
    detail: Option<String>,
    answers: &[&str],
    cx: &mut AsyncApp,
) -> Option<usize> {
    let window = cx.update(main_window).await?;
    let answer = window
        .update(cx, |_, window, cx| {
            window.prompt(level, message, detail.as_deref(), answers, cx)
        })
        .ok()?;
    answer.await.ok()
}

pub fn activate(window: WindowHandle<Workspace>, cx: &mut AsyncApp) {
    window
        .update(cx, |_, window, _| window.activate_window())
        .ok();
    cx.update(|cx| cx.activate(true));
}

fn install_message(
    installed: &Result<Installed, InstallError>,
) -> Option<(PromptLevel, String, Option<String>)> {
    let run_it = Some(format!(
        "Run tako in a terminal. It links to {}.",
        install_cli::LINK
    ));
    match installed {
        Ok(Installed::Now) => Some((
            PromptLevel::Info,
            "The tako command is installed".to_string(),
            run_it,
        )),
        Ok(Installed::Already) => Some((
            PromptLevel::Info,
            "The tako command is already installed".to_string(),
            run_it,
        )),
        Err(InstallError::Canceled) => None,
        Err(error) => Some((
            PromptLevel::Critical,
            "tako can't install the CLI".to_string(),
            Some(error.to_string()),
        )),
    }
}
