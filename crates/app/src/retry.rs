use std::time::Duration;

pub const FIRST_DELAY: Duration = Duration::from_millis(50);
pub const RECONNECT_MAX_DELAY: Duration = Duration::from_secs(1);
pub const START_LIMIT: Duration = Duration::from_secs(3);
pub const SHOW_RECONNECTING_AFTER: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPlan {
    pub max_delay: Duration,
    pub give_up_after: Option<Duration>,
    pub after_a_close: bool,
}

impl RetryPlan {
    pub fn first_connect() -> RetryPlan {
        RetryPlan {
            max_delay: FIRST_DELAY,
            give_up_after: Some(START_LIMIT),
            after_a_close: false,
        }
    }

    pub fn reconnect() -> RetryPlan {
        RetryPlan {
            max_delay: RECONNECT_MAX_DELAY,
            give_up_after: None,
            after_a_close: true,
        }
    }

    pub fn delay(&self, failed_attempts: u32) -> Duration {
        let doubled = FIRST_DELAY.saturating_mul(2u32.saturating_pow(failed_attempts));
        doubled.min(self.max_delay)
    }

    pub fn gives_up(&self, waited: Duration) -> bool {
        self.give_up_after.is_some_and(|limit| waited >= limit)
    }

    pub fn shows_reconnecting(&self, waited: Duration) -> bool {
        self.after_a_close && waited >= SHOW_RECONNECTING_AFTER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn millis(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn the_first_connect_tries_every_50_ms() {
        let plan = RetryPlan::first_connect();
        assert_eq!(plan.delay(0), millis(50));
        assert_eq!(plan.delay(5), millis(50));
    }

    #[test]
    fn the_first_connect_gives_up_after_3_seconds() {
        let plan = RetryPlan::first_connect();
        assert!(!plan.gives_up(millis(2950)));
        assert!(plan.gives_up(millis(3000)));
    }

    #[test]
    fn a_reconnect_doubles_the_wait_up_to_1_second() {
        let plan = RetryPlan::reconnect();
        let delays: Vec<_> = (0..7).map(|attempt| plan.delay(attempt)).collect();
        let expected = [50, 100, 200, 400, 800, 1000, 1000].map(millis);
        assert_eq!(delays, expected);
        assert_eq!(plan.delay(u32::MAX), millis(1000));
    }

    #[test]
    fn a_reconnect_never_gives_up() {
        assert!(!RetryPlan::reconnect().gives_up(Duration::from_secs(3600)));
    }

    #[test]
    fn only_a_reconnect_shows_reconnecting_after_1_second() {
        assert!(!RetryPlan::reconnect().shows_reconnecting(millis(999)));
        assert!(RetryPlan::reconnect().shows_reconnecting(millis(1000)));
        assert!(!RetryPlan::first_connect().shows_reconnecting(millis(2000)));
    }
}
