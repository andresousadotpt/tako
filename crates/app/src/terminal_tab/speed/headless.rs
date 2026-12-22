use std::io::{Read, Write};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;

use gpui::{AppContext, HeadlessAppContext, Task, px, size};
use gpui_platform_apple::AppleTextSystem;
use serde_json::{Value, json};
use tako_protocol::method;
use tako_protocol::types::SessionId;

use super::*;
use crate::assets;
use crate::connector::Connector;
use crate::fake_connector::FakeConnector;
use crate::previews::right_pane::compared;
use crate::previews::{SAMPLE_SESSION, SCREEN_HEIGHT, SCREEN_WIDTH};
use crate::shell;
use crate::side_pane::Tab;
use crate::workspace::{Selection, Workspace};

#[cfg(debug_assertions)]
mod real_shell;

const SPIN: Duration = Duration::from_micros(50);
const ECHO_FOLDER: &str = "/w/api";
const LINE_LENGTH: usize = 40;
const TARGET: Duration = Duration::from_millis(16);

fn headless(connector: Arc<dyn Connector>) -> HeadlessAppContext {
    let mut cx = HeadlessAppContext::with_asset_source(
        Arc::new(AppleTextSystem::new()),
        Arc::new(assets::source()),
    );
    cx.allow_parking();
    cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
    cx.run_until_parked();
    cx
}

fn wait_for<T: 'static>(task: Task<T>, cx: &mut HeadlessAppContext) -> T {
    let (sender, receiver) = mpsc::channel();
    let waiting = cx.foreground_executor().spawn(async move {
        sender.send(task.await).ok();
    });
    let mut ticked = Instant::now();
    loop {
        cx.run_until_parked();
        if let Ok(done) = receiver.try_recv() {
            drop(waiting);
            return done;
        }
        thread::sleep(SPIN);
        let now = Instant::now();
        cx.advance_clock(now - ticked);
        ticked = now;
    }
}

fn report(name: &str, summary: &Summary) -> bool {
    println!("{name}: {}", summary.as_line());
    summary.percentile_99 < TARGET
}

fn echo_terminal() -> Value {
    json!({
        "terminal": "1",
        "session": SAMPLE_SESSION,
        "folder": ECHO_FOLDER,
        "arm": null,
        "title": "echo",
        "program": null,
        "exit": null,
    })
}

fn echo_the_keys(connector: &FakeConnector) {
    let mut socket = connector.last_shell(|shell| shell.socket.try_clone().unwrap());
    thread::spawn(move || {
        let mut key = [0];
        let mut column = 0;
        while let Ok(1) = socket.read(&mut key) {
            socket.write_all(&key).unwrap();
            column += 1;
            if column == LINE_LENGTH {
                socket.write_all(b"\r\n").unwrap();
                column = 0;
            }
        }
    });
}

#[test]
#[ignore = "measures a release build with macOS's fonts: run with make check-terminal"]
fn a_key_shows_in_time_in_the_whole_window() {
    let takod = compared();
    takod.set_reply(
        method::TERMINAL_LIST,
        json!({"terminals": [echo_terminal()]}),
    );
    let connector = Arc::new(FakeConnector::new(Arc::clone(&takod), true));
    let mut cx = headless(connector.clone());
    let window = cx
        .open_window(size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT)), |window, cx| {
            let connection = shell::connection(cx);
            cx.new(|cx| Workspace::new(connection, window, cx))
        })
        .expect("can't open the headless window");
    let tab = cx
        .update(|cx| {
            window.update(cx, |workspace, window, cx| {
                let session = SessionId(SAMPLE_SESSION.to_string());
                workspace.select(Selection::Session(session), cx);
                window.activate_window();
                let pane = workspace.session_view().read(cx).side_pane().clone();
                pane.update(cx, |pane, cx| pane.pick(Tab::Terminal, cx));
                pane.read(cx).terminal().clone()
            })
        })
        .unwrap();
    let typing = cx.update(|cx| {
        cx.spawn(async move |cx| {
            let mut typist = Typist::new(tab, window.into());
            typist.open(ECHO_FOLDER.into(), 1, cx).await.unwrap();
            echo_the_keys(&connector);
            typist.type_characters(cx).await.unwrap()
        })
    });
    let summary = wait_for(typing, &mut cx);
    let is_in_time = report(
        "Key press to screen, the whole window with an echo",
        &summary,
    );
    assert!(is_in_time, "a key took 16 ms or more");
}
