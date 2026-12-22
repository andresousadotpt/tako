use std::path::PathBuf;
use std::time::{Duration, Instant};

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use futures::future::{Either, select};
use futures::{FutureExt, StreamExt};
use gpui::{AnyWindowHandle, AppContext, AsyncApp, Entity, Keystroke};

use super::view::Drawn;
use super::{ItemKey, TerminalTab};
use crate::measure::keys::{Summary, keystroke, milliseconds};

#[cfg(test)]
mod headless;

const CHARACTERS: usize = 500;
const BETWEEN_KEYS: Duration = Duration::from_millis(30);
const POLL: Duration = Duration::from_millis(20);
const QUIET: Duration = Duration::from_millis(300);
const LONGEST_WAIT: Duration = Duration::from_secs(20);
const SHELL_WITH_NO_CONFIG: &str = "exec zsh -f\n";
const PRINT_A_LOG: &str = "while :; do echo 12:04:31 GET /sync/changes 200 31ms; done\n";

pub struct Speed {
    pub quiet: Summary,
    pub next_to_a_log: Summary,
    pub attach: Duration,
}

impl Speed {
    pub fn as_lines(&self) -> String {
        let of = |summary: &Summary| {
            let (median, percentile_99) = (summary.median, summary.percentile_99);
            format!(
                "{:.1} {:.1}",
                milliseconds(median),
                milliseconds(percentile_99)
            )
        };
        format!(
            "quiet {}\nlog {}\nattach {:.1}",
            of(&self.quiet),
            of(&self.next_to_a_log),
            milliseconds(self.attach)
        )
    }
}

pub async fn measure(
    tab: Entity<TerminalTab>,
    window: AnyWindowHandle,
    folder: PathBuf,
    cx: &mut AsyncApp,
) -> Result<Speed, String> {
    let mut typist = Typist::new(tab, window);
    typist.open(folder.clone(), 1, cx).await?;
    typist.type_line(SHELL_WITH_NO_CONFIG, cx).await?;
    let quiet = typist.type_characters(cx).await?;
    typist.open(folder, 2, cx).await?;
    typist.type_line(PRINT_A_LOG, cx).await?;
    let attach = typist.go_back_to_the_first(cx).await?;
    let next_to_a_log = typist.type_characters(cx).await?;
    Ok(Speed {
        quiet,
        next_to_a_log,
        attach,
    })
}

struct Typist {
    tab: Entity<TerminalTab>,
    window: AnyWindowHandle,
    drawn: UnboundedReceiver<Drawn>,
}

impl Typist {
    fn new(tab: Entity<TerminalTab>, window: AnyWindowHandle) -> Typist {
        let (_, drawn) = unbounded();
        Typist { tab, window, drawn }
    }

    async fn open(
        &mut self,
        folder: PathBuf,
        terminals: usize,
        cx: &mut AsyncApp,
    ) -> Result<(), String> {
        cx.update(|cx| self.tab.update(cx, |tab, cx| tab.open(folder, cx)));
        let started = Instant::now();
        while cx.update(|cx| self.tab.update(cx, |tab, cx| tab.terminals(cx).len())) < terminals {
            if started.elapsed() > LONGEST_WAIT {
                return Err("the terminal didn't open".to_string());
            }
            cx.background_executor().timer(POLL).await;
        }
        self.watch(cx)?;
        self.next_frame(cx).await?;
        self.settle(cx).await;
        Ok(())
    }

    fn watch(&mut self, cx: &mut AsyncApp) -> Result<(), String> {
        let (sender, drawn) = unbounded();
        self.drawn = drawn;
        cx.update(|cx| {
            self.tab.update(cx, |tab, cx| {
                tab.focus_terminal(cx);
                let attachment = tab.attachment.as_ref()?;
                attachment
                    .view
                    .update(cx, |view, _| view.tell_when_drawn(sender));
                Some(())
            })
        })
        .ok_or_else(|| "no terminal shows".to_string())
    }

    async fn next_frame(&mut self, cx: &AsyncApp) -> Result<Drawn, String> {
        let too_long = cx.background_executor().timer(LONGEST_WAIT);
        match select(self.drawn.next(), too_long).await {
            Either::Left((Some(drawn), _)) => Ok(drawn),
            Either::Left((None, _)) => Err("the terminal closed".to_string()),
            Either::Right(_) => Err("the terminal shows nothing new".to_string()),
        }
    }

    async fn settle(&mut self, cx: &AsyncApp) {
        let mut cursor = None;
        let mut quiet = cx.background_executor().timer(QUIET);
        while let Either::Left((Some(drawn), _)) = select(self.drawn.next(), &mut quiet).await {
            if drawn.cursor != cursor {
                cursor = drawn.cursor;
                quiet = cx.background_executor().timer(QUIET);
            }
        }
    }

    async fn type_line(&mut self, line: &'static str, cx: &mut AsyncApp) -> Result<(), String> {
        for character in line.chars() {
            self.press(keystroke(character), cx)?;
        }
        self.settle(cx).await;
        Ok(())
    }

    fn press(&self, keystroke: Keystroke, cx: &mut AsyncApp) -> Result<(), String> {
        cx.update_window(self.window, |_, window, cx| {
            window.dispatch_keystroke(keystroke, cx)
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
    }

    async fn type_characters(&mut self, cx: &mut AsyncApp) -> Result<Summary, String> {
        let mut times = Vec::with_capacity(CHARACTERS);
        for _ in 0..CHARACTERS {
            times.push(self.time_one_character(cx).await?);
            cx.background_executor().timer(BETWEEN_KEYS).await;
        }
        Summary::of(times).ok_or_else(|| "no key was typed".to_string())
    }

    async fn time_one_character(&mut self, cx: &mut AsyncApp) -> Result<Duration, String> {
        while self.drawn.next().now_or_never().flatten().is_some() {}
        let before = cx.update(|cx| {
            let tab = self.tab.read(cx);
            let attachment = tab.attachment.as_ref()?;
            attachment.view.read(cx).drawn_cursor()
        });
        let started = Instant::now();
        self.press(keystroke('x'), cx)?;
        loop {
            let drawn = self.next_frame(cx).await?;
            if drawn.cursor != before {
                return Ok(drawn.at.duration_since(started));
            }
            if started.elapsed() > LONGEST_WAIT {
                return Err("the character doesn't show".to_string());
            }
        }
    }

    async fn go_back_to_the_first(&mut self, cx: &mut AsyncApp) -> Result<Duration, String> {
        let started = Instant::now();
        cx.update(|cx| {
            self.tab.update(cx, |tab, cx| {
                let first = tab.items(cx).into_iter().next();
                if let Some(first @ ItemKey::Terminal(_)) = first {
                    tab.pick(first, cx);
                }
            })
        });
        self.watch(cx)?;
        let first = self.next_frame(cx).await?;
        self.settle(cx).await;
        Ok(first.at.duration_since(started))
    }
}
