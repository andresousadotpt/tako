use std::time::Duration;

use agent_client_protocol::v1::schema::SessionUpdate;
use serde_json::Value;
use tako_protocol::usage::ContextUse;
use tokio::time::Instant;

pub const SEND_GAP: Duration = Duration::from_millis(250);

const KIND: &str = "usage_update";

#[derive(Debug, Default)]
pub struct ContextMeter {
    sent: Option<ContextUse>,
    waiting: Option<ContextUse>,
    sent_at: Option<Instant>,
    due: Option<Instant>,
}

impl ContextMeter {
    pub fn read(&mut self, context: ContextUse, now: Instant) {
        if self.sent == Some(context) {
            self.waiting = None;
            self.due = None;
            return;
        }
        self.waiting = Some(context);
        let earliest = self.sent_at.map_or(now, |sent_at| sent_at + SEND_GAP);
        self.due.get_or_insert(earliest.max(now));
    }

    pub fn due(&self) -> Option<Instant> {
        self.due
    }

    pub fn take(&mut self, now: Instant) -> Option<ContextUse> {
        self.due = None;
        let context = self.waiting.take()?;
        self.sent = Some(context);
        self.sent_at = Some(now);
        Some(context)
    }
}

pub fn is_usage(update: &Value) -> bool {
    update["sessionUpdate"] == KIND
}

pub fn context_in(update: &Value) -> Option<ContextUse> {
    match serde_json::from_value(update.clone()) {
        Ok(SessionUpdate::UsageUpdate(usage)) => Some(ContextUse {
            used: usage.used,
            size: usage.size,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn context(used: u64) -> ContextUse {
        ContextUse { used, size: 1000 }
    }

    #[test]
    fn the_first_one_goes_at_once_and_the_next_waits() {
        let mut meter = ContextMeter::default();
        let start = Instant::now();
        meter.read(context(1), start);
        assert_eq!(meter.due(), Some(start));
        assert_eq!(meter.take(start), Some(context(1)));
        assert_eq!(meter.due(), None);
        let soon = start + Duration::from_millis(10);
        meter.read(context(2), soon);
        meter.read(context(3), soon);
        assert_eq!(meter.due(), Some(start + SEND_GAP));
        assert_eq!(meter.take(start + SEND_GAP), Some(context(3)));
        assert_eq!(meter.take(start + SEND_GAP), None);
    }

    #[test]
    fn the_same_numbers_go_once() {
        let mut meter = ContextMeter::default();
        let start = Instant::now();
        meter.read(context(1), start);
        meter.take(start);
        meter.read(context(1), start + SEND_GAP);
        assert_eq!(meter.due(), None);
    }

    #[test]
    fn the_cost_is_left_out() {
        let update = json!({"sessionUpdate": KIND, "used": 5, "size": 1000, "cost": {"amount": 0.2, "currency": "USD"}});
        assert_eq!(context_in(&update), Some(context(5)));
        assert_eq!(
            context_in(&json!({"sessionUpdate": "plan", "entries": []})),
            None
        );
    }
}
