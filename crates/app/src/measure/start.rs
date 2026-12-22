use std::rc::Rc;
use std::sync::Arc;

use futures::channel::oneshot;
use gpui::{AnyWindowHandle, App, AppContext, AsyncApp, Task, WindowHandle};
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::connector::Connector;
use crate::launch::StartMeasure;
use crate::link_state::LinkState;
use crate::measure::{Measured, fail};
use crate::shell;
use crate::workspace::{Selection, Workspace};

pub fn start(measure: StartMeasure, connector: Arc<dyn Connector>, cx: &mut App) {
    shell::set_up(connector, Rc::new(|cx: &mut App| cx.quit()), cx);
    let opening = open_window(measure, cx);
    cx.spawn(async move |cx| {
        let measured = first_frame(measure, opening, cx).await;
        cx.update(|cx| report(measured, cx));
    })
    .detach();
}

fn open_window(measure: StartMeasure, cx: &mut App) -> Task<Option<WindowHandle<Workspace>>> {
    match measure {
        StartMeasure::NoDraw => shell::open_hidden_window(cx),
        StartMeasure::Window => shell::open_window(cx),
    }
}

async fn first_frame(
    measure: StartMeasure,
    opening: Task<Option<WindowHandle<Workspace>>>,
    cx: &mut AsyncApp,
) -> Measured {
    let window = opening
        .await
        .ok_or_else(|| "can't open the window".to_string())?;
    if measure == StartMeasure::Window {
        shell::activate(window, cx);
    }
    sessions_loaded(cx).await?;
    cx.update(|cx| show_newest_session(window, cx))?;
    match measure {
        StartMeasure::NoDraw => cx.update(|cx| lay_out(window.into(), cx)),
        StartMeasure::Window => next_drawn_frame(window.into(), cx).await,
    }
}

pub async fn newest_session(cx: &mut AsyncApp) -> Measured<SessionId> {
    sessions_loaded(cx).await?;
    cx.update(|cx| {
        let connection = shell::connection(cx).read(cx);
        let newest = connection.sessions().first();
        newest.map(|newest| newest.session.clone())
    })
    .ok_or_else(|| "takod has no session".to_string())
}

async fn sessions_loaded(cx: &mut AsyncApp) -> Measured {
    let connection = cx.update(|cx| shell::connection(cx));
    if let Some(loaded) = cx.update(|cx| load_outcome(connection.read(cx))) {
        return loaded;
    }
    let (sender, receiver) = oneshot::channel();
    let mut sender = Some(sender);
    let _subscription = cx.update(|cx| {
        cx.observe(&connection, move |connection, cx| {
            if let Some(loaded) = load_outcome(connection.read(cx))
                && let Some(sender) = sender.take()
            {
                sender.send(loaded).ok();
            }
        })
    });
    receiver.await.unwrap_or_else(|_| Err(no_takod()))
}

fn load_outcome(connection: &Connection) -> Option<Measured> {
    if connection.sessions_loaded() {
        return Some(Ok(()));
    }
    match connection.state() {
        LinkState::NotStarted | LinkState::NeedsApproval | LinkState::Stopped => {
            Some(Err(no_takod()))
        }
        _ => None,
    }
}

fn no_takod() -> String {
    "can't load the sessions from takod. Start takod with the same TAKO_HOME.".to_string()
}

fn show_newest_session(window: WindowHandle<Workspace>, cx: &mut App) -> Measured {
    let connection = shell::connection(cx);
    let Some(newest) = connection.read(cx).sessions().first() else {
        return Ok(());
    };
    let selection = Selection::Session(newest.session.clone());
    window
        .update(cx, |workspace, _, cx| workspace.select(selection, cx))
        .map_err(|error| error.to_string())
}

fn lay_out(window: AnyWindowHandle, cx: &mut App) -> Measured {
    cx.update_window(window, |_, window, cx| {
        let arena = window.draw(cx);
        arena.clear(cx);
    })
    .map_err(|error| error.to_string())
}

pub async fn next_drawn_frame(window: AnyWindowHandle, cx: &mut AsyncApp) -> Measured {
    let (sender, receiver) = oneshot::channel();
    cx.update_window(window, |_, window, _| {
        window.refresh();
        window.on_next_frame(|window, _| {
            window.on_next_frame(|_, _| {
                sender.send(()).ok();
            })
        });
    })
    .map_err(|error| error.to_string())?;
    receiver
        .await
        .map_err(|_| "the window closed before its first frame".to_string())
}

fn report(measured: Measured, cx: &mut App) {
    let since_start = tako_platform::process::time_since_start();
    match (measured, since_start) {
        (Ok(()), Some(since_start)) => {
            println!("{} ms", since_start.as_millis());
            cx.quit();
        }
        (Ok(()), None) => fail("the start", "can't read when the app started"),
        (Err(error), _) => fail("the start", &error),
    }
}
