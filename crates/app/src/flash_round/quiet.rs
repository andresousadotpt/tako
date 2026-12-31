use std::time::{Duration, Instant};

use gpui::{Context, Task};

use super::FlashRound;

const QUIET: Duration = Duration::from_secs(10);

pub struct QuietMoment;

#[derive(Default)]
pub struct Quiet {
    last_key: Option<Instant>,
    timer: Option<Task<()>>,
}

impl Quiet {
    pub fn you_pressed_a_key(&mut self, now: Instant) {
        self.last_key = Some(now);
    }

    fn left(&self, now: Instant) -> Option<Duration> {
        let since = now.saturating_duration_since(self.last_key?);
        QUIET.checked_sub(since).filter(|left| !left.is_zero())
    }
}

impl FlashRound {
    pub(super) fn waits_for_a_quiet_moment(&mut self, is_time: bool, cx: &mut Context<FlashRound>) {
        if !is_time {
            self.quiet.timer = None;
        } else if self.quiet.timer.is_none() {
            self.wait(QUIET, cx);
        }
    }

    fn wait(&mut self, time: Duration, cx: &mut Context<FlashRound>) {
        self.quiet.timer = Some(cx.spawn(async move |round, cx| {
            cx.background_executor().timer(time).await;
            round.update(cx, |round, cx| round.time_went_by(cx)).ok();
        }));
    }

    fn time_went_by(&mut self, cx: &mut Context<FlashRound>) {
        match self.quiet.left(cx.background_executor().now()) {
            Some(left) => self.wait(left, cx),
            None => {
                self.quiet.timer = None;
                cx.emit(QuietMoment);
            }
        }
    }
}
