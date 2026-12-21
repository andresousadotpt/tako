use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use super::headless::HeadlessTerminal;
use crate::core::CoreKind;
use crate::samples::Samples;
use crate::screen::GridSize;

const KEYS: usize = 500;
const WARM_UP: usize = 50;
const KEYS_PER_LINE: usize = 50;
const PAUSE: Duration = Duration::from_millis(20);
const KEY: &str = "x";

struct Program {
    name: &'static str,
    start: &'static str,
    ready: &'static str,
    new_line: &'static str,
}

const PROGRAMS: [Program; 2] = [
    Program {
        name: "zsh prompt",
        start: "",
        ready: "$",
        new_line: "\x15",
    },
    Program {
        name: "vim, insert mode",
        start: "/usr/bin/vim --clean -n src/core/alacritty.rs\ri",
        ready: "INSERT",
        new_line: "\r",
    },
];

#[derive(Default)]
struct KeyTimes {
    echo: Samples,
    parse: Samples,
    layout: Samples,
    gpu: Samples,
    total: Samples,
}

pub fn run(kind: CoreKind, size: GridSize) -> Result<()> {
    for program in PROGRAMS {
        let mut terminal = HeadlessTerminal::start(kind, size)?;
        terminal.send(program.start);
        terminal.wait_until(|screen| screen.text().contains(program.ready))?;
        terminal.settle();
        terminal.draw()?;
        let times = type_keys(&mut terminal, &program)?;
        println!("  {}", program.name);
        println!("    key to pixels: {}", times.total.summary("ms"));
        println!("    echo:   {}", times.echo.summary("ms"));
        println!("    parse:  {}", times.parse.summary("ms"));
        println!("    layout: {}", times.layout.summary("ms"));
        println!("    gpu:    {}", times.gpu.summary("ms"));
    }
    Ok(())
}

fn type_keys(terminal: &mut HeadlessTerminal, program: &Program) -> Result<KeyTimes> {
    let mut times = KeyTimes::default();
    let mut discarded = KeyTimes::default();
    for count in 0..WARM_UP + KEYS {
        if count % KEYS_PER_LINE == 0 {
            terminal.send(program.new_line);
        }
        terminal.settle_for(PAUSE);
        let kept = if count < WARM_UP {
            &mut discarded
        } else {
            &mut times
        };
        time_key(terminal, kept)?;
        thread::sleep(PAUSE);
    }
    Ok(times)
}

fn time_key(terminal: &mut HeadlessTerminal, times: &mut KeyTimes) -> Result<()> {
    let cursor = terminal
        .screen
        .borrow()
        .cursor
        .context("the cursor is hidden")?;
    let mut parsing = Duration::ZERO;
    let pressed = Instant::now();
    terminal.press(KEY)?;
    while !terminal.screen.borrow().shows_typed(KEY, cursor) {
        let chunk = terminal
            .next_chunk(Duration::from_secs(2))
            .context("the key never came back")?;
        let received = Instant::now();
        terminal.feed(&chunk);
        terminal.refresh();
        parsing += received.elapsed();
    }
    let echoed = pressed.elapsed() - parsing;
    let draw = terminal.draw()?;
    times.total.add_time(pressed.elapsed());
    times.echo.add_time(echoed);
    times.parse.add_time(parsing);
    times.layout.add_time(draw.layout);
    times.gpu.add_time(draw.gpu);
    Ok(())
}
