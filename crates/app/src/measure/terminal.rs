use std::path::PathBuf;
use std::pin::pin;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::future::{Either, select};
use gpui::{AnyWindowHandle, App, AppContext, AsyncApp};
use tako_protocol::types::SessionId;

use crate::connector::Connector;
use crate::measure::{Measured, at_full_speed_without_focus, fail, start};
use crate::shell;
use crate::terminal_tab::TerminalTab;
use crate::terminal_tab::speed::{self, Speed};

const LONGEST_FRAME: Duration = Duration::from_secs(5);

pub fn start(connector: Arc<dyn Connector>, cx: &mut App) {
    shell::set_up(connector, Rc::new(|cx: &mut App| cx.quit()), cx);
    cx.spawn(async move |cx| match terminal_speed(cx).await {
        Ok(speed) => {
            println!("{}", speed.as_lines());
            cx.update(|cx| cx.quit());
        }
        Err(error) => fail("the terminal", &error),
    })
    .detach();
}

async fn terminal_speed(cx: &mut AsyncApp) -> Measured<Speed> {
    let session = start::newest_session(cx).await?;
    let folder = first_folder(&session, cx).ok_or("the session has no folder")?;
    let opening = cx.update(|cx| {
        cx.activate(true);
        let connection = shell::connection(cx);
        let options = at_full_speed_without_focus(shell::window_options(cx));
        cx.open_window(options, |window, cx| {
            window.activate_window();
            cx.new(|cx| TerminalTab::shown_alone(connection, session, cx))
        })
    });
    let window = opening.await.map_err(|error| error.to_string())?;
    let tab = window.entity(cx).map_err(|error| error.to_string())?;
    let speed = speed::measure(tab, window.into(), folder, cx).await;
    if speed.is_err() {
        macos_draws(window.into(), cx).await?;
    }
    speed
}

async fn macos_draws(window: AnyWindowHandle, cx: &mut AsyncApp) -> Measured {
    let too_long = cx.background_executor().timer(LONGEST_FRAME);
    let frame = pin!(start::next_drawn_frame(window, cx));
    match select(frame, too_long).await {
        Either::Left((drawn, _)) => drawn,
        Either::Right(_) => {
            let hint = "Keep the screen on and the window in view.";
            Err(format!("macOS draws no frames for the window. {hint}"))
        }
    }
}

fn first_folder(session: &SessionId, cx: &mut AsyncApp) -> Option<PathBuf> {
    cx.update(|cx| {
        let sessions = shell::connection(cx).read(cx).sessions();
        let shown = sessions.iter().find(|one| &one.session == session)?;
        shown.folders.first().cloned()
    })
}
