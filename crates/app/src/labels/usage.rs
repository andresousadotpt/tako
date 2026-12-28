use tako_protocol::usage::{ArmUsage, ContextUse};

use crate::parts::context_card::UsageRows;
use crate::parts::context_ring::NEAR_LIMIT;

pub const TOKENS_THIS_WEEK: &str = "Tokens this week";
pub const BOTS_THIS_WEEK: &str = "Bots this week";
pub const COUNTED_FROM_MONDAY: &str =
    "Counted from Monday. Agents don't report how much of your plan is left.";
pub const NOT_REPORTED: &str = "not reported";
pub const NO_TOKENS_YET: &str = "No tokens used yet this week.";
pub const THE_FIRST_TURN_SHOWS_HERE: &str = "The first turn of an arm shows here.";
pub const COMPACTS_ON_ITS_OWN: &str =
    "When the context fills up, the agent compacts it on its own.";
pub const ALMOST_FULL: &str =
    "Almost full. The agent may compact it soon, and the arm can lose details.";
pub const REPORTS_NOTHING: &str = "This agent doesn't report its token use.";

const THOUSAND: u64 = 1_000;
const MILLION: u64 = 1_000_000;

pub fn count(tokens: u64) -> String {
    let thousands = rounded(tokens, THOUSAND);
    if tokens < THOUSAND {
        return tokens.to_string();
    }
    if thousands < THOUSAND {
        return format!("{thousands}k");
    }
    let tenths = rounded(tokens, MILLION / 10);
    match (tenths / 10, tenths % 10) {
        (millions, 0) => format!("{millions}M"),
        (millions, tenth) => format!("{millions}.{tenth}M"),
    }
}

fn rounded(count: u64, unit: u64) -> u64 {
    count.saturating_add(unit / 2) / unit
}

pub fn tokens_used(tokens: u64) -> String {
    format!("{} tokens used", count(tokens))
}

fn context(context: ContextUse) -> String {
    format!("{} / {}", count(context.used), count(context.size))
}

pub fn of_an_arm(usage: ArmUsage) -> UsageRows {
    let note = match usage {
        ArmUsage {
            context: Some(context),
            ..
        } if context.share() >= NEAR_LIMIT => Some(ALMOST_FULL),
        ArmUsage {
            context: Some(_), ..
        } => Some(COMPACTS_ON_ITS_OWN),
        ArmUsage {
            context: None,
            tokens: None,
        } => Some(REPORTS_NOTHING),
        ArmUsage { .. } => None,
    };
    UsageRows {
        context: usage
            .context
            .map(|used| (context(used).into(), used.share())),
        used_in_task: usage
            .tokens
            .map(|tokens| format!("{} tokens", count(tokens)).into()),
        note: note.map(Into::into),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_counts_are_short() {
        for (tokens, shown) in [
            (0, "0"),
            (950, "950"),
            (1_000, "1k"),
            (84_210, "84k"),
            (999_499, "999k"),
            (999_500, "1M"),
            (2_400_000, "2.4M"),
            (12_000_000, "12M"),
        ] {
            assert_eq!(count(tokens), shown);
        }
    }

    #[test]
    fn the_note_says_what_the_agent_reported() {
        let note = |used: Option<u64>, tokens| {
            let context = used.map(|used| ContextUse {
                used,
                size: 200_000,
            });
            of_an_arm(ArmUsage { context, tokens }).note
        };
        assert_eq!(note(Some(84_210), None), Some(COMPACTS_ON_ITS_OWN.into()));
        assert_eq!(note(Some(160_000), None), Some(ALMOST_FULL.into()));
        assert_eq!(note(None, None), Some(REPORTS_NOTHING.into()));
        assert_eq!(note(None, Some(5)), None);
    }
}
