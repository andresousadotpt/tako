use std::collections::VecDeque;
use std::time::Duration;

use serde_json::Value;
use tako_protocol::arm::ArmId;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::time::Instant;

use super::queued::QueuedPrompt;

pub const QUOTA_EXCEEDED: i32 = -32003;
pub const INTERNAL_ERROR: i32 = -32603;
pub const RATE_LIMIT_KIND: &str = "rate_limit";
pub const FIRST_BACKOFF: Duration = Duration::from_secs(60);
pub const LONGEST_BACKOFF: Duration = Duration::from_secs(30 * 60);
pub const DRAIN_GAP: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RateLimit {
    ResetsAt { at: OffsetDateTime, text: String },
    Backoff,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub arm: ArmId,
    pub prompt: QueuedPrompt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pause {
    pub until: Instant,
    pub until_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Open,
    Paused(Instant),
    Probing(ArmId),
    Draining,
}

#[derive(Debug, Clone)]
pub struct PauseQueue {
    state: State,
    waiting: VecDeque<Waiting>,
    backoff: Option<Duration>,
    until_text: Option<String>,
}

impl Default for PauseQueue {
    fn default() -> PauseQueue {
        PauseQueue {
            state: State::Open,
            waiting: VecDeque::new(),
            backoff: None,
            until_text: None,
        }
    }
}

impl PauseQueue {
    pub fn submit(&mut self, waiting: Waiting) -> Option<Waiting> {
        if self.state == State::Open {
            return Some(waiting);
        }
        self.waiting.push_back(waiting);
        None
    }

    pub fn prompts_of(&self, arm: &ArmId) -> Vec<QueuedPrompt> {
        self.waiting
            .iter()
            .filter(|waiting| waiting.arm == *arm)
            .map(|waiting| waiting.prompt.clone())
            .collect()
    }

    pub fn is_paused(&self) -> bool {
        matches!(self.state, State::Paused(_))
    }

    pub fn until_text(&self) -> Option<String> {
        self.until_text.clone()
    }

    pub fn pause(
        &mut self,
        limit: &RateLimit,
        failed: Waiting,
        now: Instant,
        wall_now: OffsetDateTime,
    ) -> Pause {
        self.waiting.push_front(failed);
        let (wait, until_text) = match limit {
            RateLimit::ResetsAt { at, text } => (until_reset(*at, wall_now), Some(text.clone())),
            RateLimit::Backoff => (self.next_backoff(), None),
        };
        let until = now + wait;
        self.state = State::Paused(until);
        self.until_text.clone_from(&until_text);
        Pause { until, until_text }
    }

    pub fn release_due(&mut self, now: Instant) -> Option<Waiting> {
        let State::Paused(until) = self.state else {
            return None;
        };
        if now < until {
            return None;
        }
        let Some(first) = self.waiting.pop_front() else {
            self.state = State::Open;
            return None;
        };
        self.state = State::Probing(first.arm.clone());
        Some(first)
    }

    pub fn went_on(&mut self, arm: &ArmId) -> bool {
        if self.state != State::Probing(arm.clone()) {
            return false;
        }
        self.state = State::Draining;
        self.backoff = None;
        true
    }

    pub fn forget(&mut self, arm: &ArmId) -> bool {
        self.waiting.retain(|waiting| waiting.arm != *arm);
        self.went_on(arm)
    }

    pub fn next_to_drain(&mut self) -> Option<Waiting> {
        if self.state != State::Draining {
            return None;
        }
        let next = self.waiting.pop_front();
        if next.is_none() {
            self.state = State::Open;
        }
        next
    }

    fn next_backoff(&mut self) -> Duration {
        let next = self
            .backoff
            .map_or(FIRST_BACKOFF, |last| (last * 2).min(LONGEST_BACKOFF));
        self.backoff = Some(next);
        next
    }
}

fn until_reset(at: OffsetDateTime, wall_now: OffsetDateTime) -> Duration {
    Duration::try_from(at - wall_now).unwrap_or(Duration::ZERO)
}

pub fn rate_limit(code: i32, data: Option<&Value>) -> Option<RateLimit> {
    match code {
        QUOTA_EXCEEDED => Some(resets_at(data).unwrap_or(RateLimit::Backoff)),
        INTERNAL_ERROR if is_rate_limit_kind(data) => Some(RateLimit::Backoff),
        _ => None,
    }
}

fn resets_at(data: Option<&Value>) -> Option<RateLimit> {
    let text = data?.get("resetsAt")?.as_str()?;
    let at = OffsetDateTime::parse(text, &Rfc3339).ok()?;
    Some(RateLimit::ResetsAt {
        at,
        text: text.to_string(),
    })
}

fn is_rate_limit_kind(data: Option<&Value>) -> bool {
    data.and_then(|data| data.get("errorKind"))
        .and_then(Value::as_str)
        == Some(RATE_LIMIT_KIND)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    const WALL_NOW: OffsetDateTime = datetime!(2026-12-19 13:00 UTC);

    fn yours(prompt: &str) -> QueuedPrompt {
        QueuedPrompt::Yours(prompt.to_string())
    }

    fn waiting(arm: &str, prompt: &str) -> Waiting {
        Waiting {
            arm: ArmId(arm.to_string()),
            prompt: yours(prompt),
        }
    }

    fn reset_at_two() -> RateLimit {
        rate_limit(
            QUOTA_EXCEEDED,
            Some(&json!({"resetsAt": "2026-12-19T14:00:00Z"})),
        )
        .unwrap()
    }

    #[test]
    fn a_quota_error_with_a_reset_time_pauses_until_then() {
        assert_eq!(
            reset_at_two(),
            RateLimit::ResetsAt {
                at: datetime!(2026-12-19 14:00 UTC),
                text: "2026-12-19T14:00:00Z".to_string(),
            }
        );
    }

    #[test]
    fn a_quota_error_with_no_reset_time_backs_off() {
        assert_eq!(rate_limit(QUOTA_EXCEEDED, None), Some(RateLimit::Backoff));
        let bad_time = json!({"resetsAt": "at two"});
        assert_eq!(
            rate_limit(QUOTA_EXCEEDED, Some(&bad_time)),
            Some(RateLimit::Backoff)
        );
    }

    #[test]
    fn an_internal_error_with_rate_limit_kind_backs_off() {
        let data = json!({"errorKind": "rate_limit"});
        assert_eq!(
            rate_limit(INTERNAL_ERROR, Some(&data)),
            Some(RateLimit::Backoff)
        );
    }

    #[test]
    fn other_errors_are_no_rate_limit() {
        assert_eq!(rate_limit(INTERNAL_ERROR, None), None);
        assert_eq!(
            rate_limit(-32000, Some(&json!({"resetsAt": "2026-12-19T14:00:00Z"}))),
            None
        );
    }

    #[test]
    fn prompts_go_out_at_once_when_open() {
        let mut queue = PauseQueue::default();
        assert_eq!(queue.submit(waiting("a", "one")), Some(waiting("a", "one")));
    }

    #[test]
    fn pauses_until_the_reset_time() {
        let mut queue = PauseQueue::default();
        let now = Instant::now();
        let pause = queue.pause(&reset_at_two(), waiting("a", "one"), now, WALL_NOW);
        assert_eq!(pause.until, now + Duration::from_secs(3600));
        assert_eq!(pause.until_text.as_deref(), Some("2026-12-19T14:00:00Z"));
        assert!(queue.is_paused());
    }

    #[test]
    fn prompts_wait_in_order_and_the_failed_one_goes_first() {
        let mut queue = PauseQueue::default();
        let now = Instant::now();
        let pause = queue.pause(&RateLimit::Backoff, waiting("a", "failed"), now, WALL_NOW);
        assert_eq!(queue.submit(waiting("b", "two")), None);
        assert_eq!(queue.submit(waiting("a", "three")), None);
        assert_eq!(queue.release_due(now), None);
        assert_eq!(queue.release_due(pause.until), Some(waiting("a", "failed")));
        assert_eq!(queue.next_to_drain(), None);
        assert!(queue.went_on(&ArmId("a".to_string())));
        assert_eq!(queue.next_to_drain(), Some(waiting("b", "two")));
        assert_eq!(queue.next_to_drain(), Some(waiting("a", "three")));
        assert_eq!(queue.next_to_drain(), None);
        assert_eq!(
            queue.submit(waiting("a", "four")),
            Some(waiting("a", "four"))
        );
    }

    #[test]
    fn lists_the_prompts_of_one_arm_in_order() {
        let mut queue = PauseQueue::default();
        queue.pause(
            &RateLimit::Backoff,
            waiting("a", "one"),
            Instant::now(),
            WALL_NOW,
        );
        queue.submit(waiting("b", "two"));
        queue.submit(waiting("a", "three"));
        assert_eq!(
            queue.prompts_of(&ArmId("a".to_string())),
            [yours("one"), yours("three")]
        );
    }

    #[test]
    fn only_the_released_arm_can_go_on() {
        let mut queue = PauseQueue::default();
        let now = Instant::now();
        let pause = queue.pause(&RateLimit::Backoff, waiting("a", "one"), now, WALL_NOW);
        queue.release_due(pause.until);
        assert!(!queue.went_on(&ArmId("b".to_string())));
        assert!(queue.went_on(&ArmId("a".to_string())));
    }

    #[test]
    fn a_stopped_arm_leaves_the_queue_and_lets_the_rest_go_on() {
        let mut queue = PauseQueue::default();
        let now = Instant::now();
        let pause = queue.pause(&RateLimit::Backoff, waiting("a", "one"), now, WALL_NOW);
        queue.submit(waiting("a", "two"));
        queue.submit(waiting("b", "three"));
        queue.release_due(pause.until);
        assert!(queue.forget(&ArmId("a".to_string())));
        assert_eq!(queue.next_to_drain(), Some(waiting("b", "three")));
    }

    #[test]
    fn a_second_rate_limit_pauses_again_with_a_longer_backoff() {
        let mut queue = PauseQueue::default();
        let now = Instant::now();
        let first = queue.pause(&RateLimit::Backoff, waiting("a", "one"), now, WALL_NOW);
        assert_eq!(first.until, now + FIRST_BACKOFF);
        let released = queue.release_due(first.until).unwrap();
        let second = queue.pause(&RateLimit::Backoff, released, first.until, WALL_NOW);
        assert_eq!(second.until, first.until + FIRST_BACKOFF * 2);
        assert!(queue.is_paused());
        assert_eq!(queue.release_due(second.until), Some(waiting("a", "one")));
    }

    #[test]
    fn backoff_stops_at_thirty_minutes() {
        let mut queue = PauseQueue::default();
        let now = Instant::now();
        let waits: Vec<Duration> = (0..7)
            .map(|_| {
                queue
                    .pause(&RateLimit::Backoff, waiting("a", "one"), now, WALL_NOW)
                    .until
                    - now
            })
            .collect();
        assert_eq!(waits[5], LONGEST_BACKOFF);
        assert_eq!(waits[6], LONGEST_BACKOFF);
    }

    #[test]
    fn a_reset_time_in_the_past_releases_at_once() {
        let mut queue = PauseQueue::default();
        let now = Instant::now();
        let late = datetime!(2026-12-19 15:00 UTC);
        queue.pause(&reset_at_two(), waiting("a", "one"), now, late);
        assert_eq!(queue.release_due(now), Some(waiting("a", "one")));
    }
}
