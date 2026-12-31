use tako_protocol::learner::WhyNotChecked;

pub const CLEAR_ONE: &str = "Clear one";
pub const ESC: &str = "Esc";
pub const NOT_NOW: &str = "Not now";
pub const WHAT_AND_WHY: &str = "What does this code do, and why?";
pub const IN_YOUR_WORDS: &str = "In one or two sentences";
pub const CHECK: &str = "Check";
pub const CHECKING: &str = "Checking…";
pub const TRY_AGAIN: &str = "Try again";
pub const ONE_GAP: &str = "Almost. One gap:";
pub const SOMETHING_IS_MISSING: &str = "Something is missing. Look at the code again.";
pub const RIGHT: &str = "Right.";
pub const IT_STAYS: &str = "It stays in your ledger. Try it in a learning session.";
pub const BACK_TO_PROGRESS: &str = "Back to Progress";

pub fn right(why: Option<&str>) -> String {
    match why {
        Some(why) => format!("{RIGHT} {why}"),
        None => RIGHT.to_string(),
    }
}

pub fn off_your_ledger(left: Option<usize>) -> String {
    let off = "It's off your ledger.";
    match left {
        None => off.to_string(),
        Some(0) => format!("{off} Nothing else waits."),
        Some(1) => format!("{off} 1 item is left."),
        Some(left) => format!("{off} {left} items are left."),
    }
}

pub fn not_checked(why: WhyNotChecked) -> String {
    let why = match why {
        WhyNotChecked::NoAgentIsReady => "no agent is ready",
        WhyNotChecked::AgentsCantReadTheFile => "agents can't read this file",
        WhyNotChecked::NoAnswer => "the agent gave no answer",
    };
    format!("Not checked: {why}. Nothing counts.")
}

pub fn cant_save(why: &str) -> String {
    format!("tako can't save it: {why}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_right_answer_says_how_many_items_are_left() {
        assert_eq!(off_your_ledger(None), "It's off your ledger.");
        let says = "It's off your ledger. Nothing else waits.";
        assert_eq!(off_your_ledger(Some(0)), says);
        let says = "It's off your ledger. 1 item is left.";
        assert_eq!(off_your_ledger(Some(1)), says);
        let says = "It's off your ledger. 4 items are left.";
        assert_eq!(off_your_ledger(Some(4)), says);
    }

    #[test]
    fn it_says_why_nobody_checked_it() {
        let says = "Not checked: no agent is ready. Nothing counts.";
        assert_eq!(not_checked(WhyNotChecked::NoAgentIsReady), says);
    }
}
