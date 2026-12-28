use tako_protocol::evidence::{EvidenceVerdict, Idea};
use tako_terminal::visible;

pub const EVIDENCE: &str = "Evidence";
pub const NONE_YET: &str = "No evidence yet";
pub const NOT_PROVEN: &str = "No idea is proven yet. The Writer won't change anything.";

pub fn verdict(verdict: EvidenceVerdict) -> &'static str {
    match verdict {
        EvidenceVerdict::Supports => "supports it",
        EvidenceVerdict::Against => "goes against it",
        EvidenceVerdict::Cause => "the cause",
    }
}

pub fn idea(idea: &Idea) -> String {
    let text = visible(&idea.text);
    if idea.yours {
        format!("Your idea: {text}")
    } else {
        format!("Idea {}: {text}", idea.number)
    }
}

pub fn testing(arms: usize) -> String {
    match arms {
        0 => "It shows here when an arm tests an idea.".to_string(),
        1 => "1 arm tests an idea.".to_string(),
        many => format!("{many} arms test an idea each."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn your_own_idea_has_no_number() {
        let mut one = Idea {
            number: 1,
            text: "the key has the locale in it".to_string(),
            yours: true,
        };
        assert_eq!(idea(&one), "Your idea: the key has the locale in it");
        one.yours = false;
        assert_eq!(idea(&one), "Idea 1: the key has the locale in it");
    }
}
