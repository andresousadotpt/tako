use std::cell::RefCell;
use std::process;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use futures::StreamExt;
use futures::channel::{mpsc, oneshot};
use gpui::{
    App, AppContext, AsyncApp, Bounds, Keystroke, Window, WindowBounds, WindowHandle, WindowOptions,
};

use crate::core::{CoreKind, TerminalCore};
use crate::grid_view::{GridView, SharedScreen, grid_pixels, load_font};
use crate::samples::Samples;
use crate::screen::{GridSize, Position, Screen};
use crate::shell::{PROMPT, Shell};

const KEYS: usize = 100;
const WARM_UP: usize = 10;
const KEYS_PER_LINE: usize = 50;
const START_UP: Duration = Duration::from_millis(700);
const SHORTEST_PAUSE: Duration = Duration::from_millis(20);
const PAUSE_STEP: Duration = Duration::from_micros(167);
const PAUSE_STEPS: usize = 100;
const PAUSE_STRIDE: usize = 37;
const LONGEST_RUN: Duration = Duration::from_secs(10);
const KEY: &str = "x";

struct PendingKey {
    cursor: Position,
    pressed: Instant,
    shown: Option<oneshot::Sender<KeyTimes>>,
}

struct KeyTimes {
    painted: Duration,
    next_frame: Duration,
}

type Pending = Rc<RefCell<Option<PendingKey>>>;

pub fn run(kind: CoreKind, size: GridSize) -> Result<()> {
    quit_after(LONGEST_RUN);
    let core = kind.create(size)?;
    gpui_platform::application().run(move |cx| {
        load_font(cx);
        let result = open(core, size, cx);
        if let Err(error) = result {
            eprintln!("can't open the window: {error:#}");
            cx.quit();
        }
    });
    Ok(())
}

fn quit_after(limit: Duration) {
    thread::spawn(move || {
        thread::sleep(limit);
        eprintln!("the window ran too long");
        process::exit(1);
    });
}

fn open(core: Box<dyn TerminalCore>, size: GridSize, cx: &mut App) -> Result<()> {
    let (sender, output) = mpsc::unbounded();
    let shell = Rc::new(Shell::start(size, move |chunk| {
        sender.unbounded_send(chunk).is_ok()
    })?);
    let screen = Rc::new(RefCell::new(Screen::new(size)));
    let pending = Pending::default();
    let bounds = Bounds::centered(None, grid_pixels(size, cx), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..WindowOptions::default()
    };
    let opening = cx.open_window(options, {
        let screen = screen.clone();
        let shell = shell.clone();
        let pending = pending.clone();
        move |window, cx| {
            let on_key = Rc::new(move |text: &str| shell.send(text.as_bytes()));
            let on_paint = Rc::new(move |screen: &Screen, window: &mut Window| {
                note_painted_key(&pending, screen, window);
            });
            cx.new(|cx| GridView::new(screen, on_key, on_paint, window, cx))
        }
    });
    cx.activate(true);
    cx.spawn(async move |cx| {
        let measured = async {
            let window = opening.await?;
            show_output(core, shell.clone(), screen.clone(), output, window, cx);
            type_keys(&shell, &screen, &pending, window, cx).await
        }
        .await;
        if let Err(error) = measured {
            eprintln!("can't measure: {error:#}");
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
    Ok(())
}

fn show_output(
    mut core: Box<dyn TerminalCore>,
    shell: Rc<Shell>,
    screen: SharedScreen,
    mut output: mpsc::UnboundedReceiver<Vec<u8>>,
    window: WindowHandle<GridView>,
    cx: &AsyncApp,
) {
    cx.spawn(async move |cx| {
        while let Some(chunk) = output.next().await {
            core.feed(&chunk);
            let replies = core.take_replies();
            if !replies.is_empty() {
                shell.send(&replies);
            }
            core.refresh(&mut screen.borrow_mut());
            if window.update(cx, |_, _, cx| cx.notify()).is_err() {
                break;
            }
        }
    })
    .detach();
}

async fn type_keys(
    shell: &Shell,
    screen: &SharedScreen,
    pending: &Pending,
    window: WindowHandle<GridView>,
    cx: &mut AsyncApp,
) -> Result<()> {
    cx.background_executor().timer(START_UP).await;
    ensure!(
        screen.borrow().text().contains(PROMPT),
        "the shell didn't start in time"
    );
    let mut painted = Samples::default();
    let mut next_frame = Samples::default();
    for count in 0..WARM_UP + KEYS {
        if count % KEYS_PER_LINE == 0 {
            shell.send(b"\x15");
        }
        cx.background_executor().timer(uneven_pause(count)).await;
        let times = press_key(screen, pending, window, cx).await?;
        if count >= WARM_UP {
            painted.add_time(times.painted);
            next_frame.add_time(times.next_frame);
        }
    }
    let (active, interval) = window.update(cx, |_, window, cx| {
        (window.is_window_active(), window.refresh_interval(cx))
    })?;
    ensure!(active, "the window wasn't active, so macOS slowed it down");
    println!("  refresh interval: {interval:?}");
    println!("  key to painted frame: {}", painted.summary("ms"));
    println!("  key to the next frame: {}", next_frame.summary("ms"));
    Ok(())
}

fn uneven_pause(count: usize) -> Duration {
    let step = count * PAUSE_STRIDE % PAUSE_STEPS;
    SHORTEST_PAUSE + PAUSE_STEP * step as u32
}

async fn press_key(
    screen: &SharedScreen,
    pending: &Pending,
    window: WindowHandle<GridView>,
    cx: &mut AsyncApp,
) -> Result<KeyTimes> {
    let (sender, shown) = oneshot::channel();
    let cursor = screen.borrow().cursor.context("the cursor is hidden")?;
    let keystroke = Keystroke::parse(KEY)?;
    window.update(cx, |_, window, cx| {
        window.defer(cx, move |window, cx| {
            window.dispatch_keystroke(keystroke, cx);
        });
        pending.replace(Some(PendingKey {
            cursor,
            pressed: Instant::now(),
            shown: Some(sender),
        }));
    })?;
    Ok(shown.await?)
}

fn note_painted_key(pending: &Pending, screen: &Screen, window: &mut Window) {
    let is_shown = pending
        .borrow()
        .as_ref()
        .is_some_and(|key| screen.shows_typed(KEY, key.cursor));
    if !is_shown {
        return;
    }
    let Some(mut key) = pending.take() else {
        return;
    };
    let painted = key.pressed.elapsed();
    window.on_next_frame(move |_, _| {
        if let Some(shown) = key.shown.take() {
            let next_frame = key.pressed.elapsed();
            shown
                .send(KeyTimes {
                    painted,
                    next_frame,
                })
                .ok();
        }
    });
}
