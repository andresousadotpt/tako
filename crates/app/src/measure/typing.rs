use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{AnyWindowHandle, App, AppContext, AsyncApp, Entity, WindowHandle, WindowOptions};
use tako_protocol::types::SessionId;

use crate::connector::Connector;
use crate::editor::view::{EditorView, OpenInEditor};
use crate::measure::frames::{ReadFrames, frames_of};
use crate::measure::keys::{KEYS, KeyTimes, Summary, keys};
use crate::measure::{Measured, fail, start};
use crate::shell;

const BETWEEN_TWO_KEYS: Duration = Duration::from_millis(30);
const BETWEEN_TWO_LOOKS: Duration = Duration::from_millis(50);
const LONGEST_WAIT: Duration = Duration::from_secs(10);
const LOST_KEYS_ALLOWED: usize = KEYS / 100;

pub fn start(file: PathBuf, connector: Arc<dyn Connector>, cx: &mut App) {
    shell::set_up(connector, Rc::new(|cx: &mut App| cx.quit()), cx);
    cx.spawn(async move |cx| match type_into(&file, cx).await {
        Ok(summary) => {
            println!("{}", summary.as_line());
            cx.update(|cx| cx.quit());
        }
        Err(error) => fail("typing", &error),
    })
    .detach();
}

async fn type_into(file: &Path, cx: &mut AsyncApp) -> Measured<Summary> {
    let session = start::newest_session(cx).await?;
    let (window, editor) = open_editor(session, cx).await?;
    let read_frames = cx
        .update(|cx| frames_of(window.window_id(), cx))
        .ok_or("build tako-app with `--features measure`")?;
    open_file(file, window, &editor, cx).await?;
    start::next_drawn_frame(window.into(), cx).await?;
    let length = text_length(&editor, cx);
    let times = press_each_key(window.into(), read_frames, cx).await?;
    if text_length(&editor, cx) < length + KEYS / 2 {
        return Err("the keys didn't reach the text".to_string());
    }
    if times.len() + LOST_KEYS_ALLOWED < KEYS {
        return Err(format!(
            "macOS drew a frame for only {} of {KEYS} keys. Keep the screen on and the window in view.",
            times.len()
        ));
    }
    Summary::of(times).ok_or_else(|| "no key was typed".to_string())
}

async fn open_editor(
    session: SessionId,
    cx: &mut AsyncApp,
) -> Measured<(WindowHandle<EditorView>, Entity<EditorView>)> {
    let connection = cx.update(|cx| shell::connection(cx));
    let loading = session.clone();
    connection
        .update(cx, |connection, cx| connection.load_session(loading, cx))
        .await
        .map_err(|error| format!("can't load the session: {error}"))?;
    let opening = cx.update(|cx| {
        cx.activate(true);
        let options = at_full_speed_without_focus(shell::window_options(cx));
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let mut editor = EditorView::new(connection, window, cx);
                editor.show(Some(session), cx);
                editor
            })
        })
    });
    let window = opening.await.map_err(|error| error.to_string())?;
    let editor = window.entity(cx).map_err(|error| error.to_string())?;
    Ok((window, editor))
}

fn at_full_speed_without_focus(options: WindowOptions) -> WindowOptions {
    WindowOptions {
        inactive_frame_interval: None,
        ..options
    }
}

async fn open_file(
    file: &Path,
    window: WindowHandle<EditorView>,
    editor: &Entity<EditorView>,
    cx: &mut AsyncApp,
) -> Measured {
    let file = OpenInEditor {
        path: file.to_path_buf(),
        line: Some(middle_line(file)?),
    };
    window
        .update(cx, |editor, window, cx| {
            window.activate_window();
            editor.open(file, window, cx);
        })
        .map_err(|error| error.to_string())?;
    let started = Instant::now();
    while started.elapsed() < LONGEST_WAIT {
        let can_edit = |editor: &EditorView| Some(!editor.shown_file()?.is_read_only());
        match editor.read_with(cx, |editor, _| can_edit(editor)) {
            Some(true) => return Ok(()),
            Some(false) => return Err("the file isn't in the newest session's folder".to_string()),
            None => cx.background_executor().timer(BETWEEN_TWO_LOOKS).await,
        }
    }
    Err("the file didn't open".to_string())
}

pub fn middle_line(file: &Path) -> Measured<u32> {
    let text = fs::read_to_string(file).map_err(|error| error.to_string())?;
    Ok((text.lines().count() / 2) as u32 + 1)
}

fn text_length(editor: &Entity<EditorView>, cx: &mut AsyncApp) -> usize {
    editor.read_with(cx, |editor, cx| {
        let file = editor.shown_file();
        file.map_or(0, |file| file.text.read(cx).text().len())
    })
}

async fn press_each_key(
    window: AnyWindowHandle,
    mut read_frames: ReadFrames,
    cx: &mut AsyncApp,
) -> Measured<Vec<Duration>> {
    read_frames();
    let mut times = KeyTimes::default();
    for key in keys() {
        times.pressed(Instant::now());
        cx.update_window(window, |_, window, cx| window.dispatch_keystroke(key, cx))
            .map_err(|error| error.to_string())?;
        cx.background_executor().timer(BETWEEN_TWO_KEYS).await;
        times.shown_in(&read_frames());
    }
    cx.background_executor().timer(LONGEST_WAIT / 20).await;
    times.shown_in(&read_frames());
    Ok(times.finish())
}
