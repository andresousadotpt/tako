use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(5 * 60);
const SECOND: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Clock {
    spent: Duration,
    runs_since: Option<Instant>,
}

impl Clock {
    pub fn go(&mut self, now: Instant) {
        self.runs_since.get_or_insert(now);
    }

    pub fn wait(&mut self, now: Instant) {
        self.spent = self.spent(now);
        self.runs_since = None;
    }

    pub fn spent(&self, now: Instant) -> Duration {
        let since = self.runs_since;
        self.spent + since.map_or(Duration::ZERO, |since| now.duration_since(since))
    }

    pub fn left(&self, now: Instant) -> Duration {
        LIMIT.saturating_sub(self.spent(now))
    }

    pub fn is_over(&self, now: Instant) -> bool {
        self.left(now).is_zero()
    }

    pub fn has_started(&self) -> bool {
        self.runs_since.is_some() || !self.spent.is_zero()
    }

    pub fn share_left(&self, now: Instant) -> f32 {
        self.left(now).as_secs_f32() / LIMIT.as_secs_f32()
    }

    pub fn next_tick(&self, now: Instant) -> Option<Duration> {
        let left = self.left(now);
        if self.runs_since.is_none() || left.is_zero() {
            return None;
        }
        let of_this_second = Duration::from_nanos(left.subsec_nanos().into());
        Some(if of_this_second.is_zero() {
            SECOND
        } else {
            of_this_second
        })
    }

    #[cfg(test)]
    pub fn after(spent: Duration) -> Clock {
        Clock {
            spent,
            runs_since: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn only_the_time_it_runs_counts() {
        let start = Instant::now();
        let mut clock = Clock::default();
        assert!(!clock.has_started());
        clock.go(start);
        clock.go(after(start, 10_000));
        clock.wait(after(start, 48_000));
        assert_eq!(clock.spent(after(start, 90_000)).as_secs(), 48);
        clock.go(after(start, 100_000));
        assert_eq!(clock.spent(after(start, 102_000)).as_secs(), 50);
        assert!(clock.has_started());
    }

    #[test]
    fn it_is_over_after_5_minutes_and_still_counts() {
        let start = Instant::now();
        let mut clock = Clock::default();
        clock.go(start);
        assert!(!clock.is_over(after(start, 299_999)));
        let late = after(start, 330_000);
        assert!(clock.is_over(late));
        assert_eq!(
            (clock.left(late), clock.share_left(late)),
            (Duration::ZERO, 0.)
        );
        assert_eq!(clock.spent(late).as_secs(), 330);
        assert_eq!(clock.next_tick(late), None);
    }

    #[test]
    fn it_ticks_when_the_shown_second_ends() {
        let start = Instant::now();
        let mut clock = Clock::default();
        assert_eq!(clock.next_tick(start), None);
        clock.go(start);
        assert_eq!(clock.next_tick(start), Some(SECOND));
        let late_tick = clock.next_tick(after(start, 1_250));
        assert_eq!(late_tick, Some(Duration::from_millis(750)));
    }
}
