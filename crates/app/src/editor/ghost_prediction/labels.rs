use tako_protocol::ghost_prediction::Predictor;

pub const ON: &str = "Ghost prediction on";
pub const OFF: &str = "Ghost prediction off";
pub const NOT_IN_THIS_FILE: &str = "No ghost prediction in this file";
pub const STOPPED: &str = "Ghost prediction stopped until you open another file";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeWith {
    Tab,
    Click,
}

pub fn failed(reason: &str) -> String {
    format!("No ghost prediction: {}", reason.trim_end_matches('.'))
}

pub fn take(from: &Predictor, with: TakeWith) -> String {
    let how = match with {
        TakeWith::Tab => "Tab to take",
        TakeWith::Click => "Click to take",
    };
    format!("{} · {how}", name(from))
}

pub fn same(from: &Predictor) -> String {
    let name = name(from);
    if matches!(from, Predictor::Arm(_)) && is_a_role(name) {
        format!("Same as the {name}'s")
    } else {
        format!("Same as {name}'s")
    }
}

fn is_a_role(arm: &str) -> bool {
    !arm.ends_with(|letter: char| letter.is_ascii_digit())
}

fn name(from: &Predictor) -> &str {
    match from {
        Predictor::Arm(arm) => &arm.0,
        Predictor::Agent(agent) => agent,
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::arm::ArmId;

    use super::*;

    #[test]
    fn a_role_gets_an_article_and_an_agents_name_does_not() {
        let arm = |name: &str| Predictor::Arm(ArmId(name.to_string()));
        assert_eq!(same(&arm("Writer")), "Same as the Writer's");
        assert_eq!(same(&arm("claude-1")), "Same as claude-1's");
        let agent = Predictor::Agent("Claude Code".to_string());
        assert_eq!(same(&agent), "Same as Claude Code's");
    }

    #[test]
    fn a_reason_has_no_period_at_its_end() {
        let shown = failed("Claude Code stopped.");
        assert_eq!(shown, "No ghost prediction: Claude Code stopped");
    }
}
