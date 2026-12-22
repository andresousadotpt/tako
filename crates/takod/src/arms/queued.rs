use serde::{Deserialize, Serialize};

pub const GO_ON: &str = "Go on";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum QueuedPrompt {
    Yours(String),
    Resend {
        resend: String,
    },
    Tako {
        tako: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt: Option<String>,
    },
}

impl QueuedPrompt {
    pub fn going_on(self) -> QueuedPrompt {
        QueuedPrompt::Tako {
            tako: GO_ON.to_string(),
            prompt: self.yours().map(str::to_string),
        }
    }

    pub fn yours(&self) -> Option<&str> {
        match self {
            QueuedPrompt::Yours(text) | QueuedPrompt::Resend { resend: text } => Some(text),
            QueuedPrompt::Tako { prompt, .. } => prompt.as_deref(),
        }
    }

    pub fn for_a_new_agent_session(self) -> QueuedPrompt {
        match self {
            QueuedPrompt::Tako {
                prompt: Some(prompt),
                ..
            } => QueuedPrompt::Resend { resend: prompt },
            other => other,
        }
    }

    pub fn text(&self) -> &str {
        match self {
            QueuedPrompt::Yours(text)
            | QueuedPrompt::Resend { resend: text }
            | QueuedPrompt::Tako { tako: text, .. } => text,
        }
    }

    pub fn sent_again(self) -> QueuedPrompt {
        match self {
            QueuedPrompt::Yours(text) => QueuedPrompt::Resend { resend: text },
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yours(text: &str) -> QueuedPrompt {
        QueuedPrompt::Yours(text.to_string())
    }

    #[test]
    fn only_a_prompt_that_isnt_new_gets_a_mark_in_the_file() {
        let queue = vec![
            yours("Fix the bug").sent_again(),
            yours("Write the docs").going_on(),
            yours("Add a test"),
        ];
        let text = serde_saphyr::to_string(&queue).unwrap();
        assert_eq!(
            text,
            "- resend: Fix the bug\n- tako: Go on\n  prompt: Write the docs\n- Add a test\n"
        );
        let read: Vec<QueuedPrompt> = serde_saphyr::from_str(&text).unwrap();
        assert_eq!(read, queue);
    }

    #[test]
    fn reads_an_old_queue_with_no_marks() {
        let read: Vec<QueuedPrompt> = serde_saphyr::from_str("- Fix the bug\n- Go on\n").unwrap();
        assert_eq!(read, [yours("Fix the bug"), yours("Go on")]);
    }

    #[test]
    fn a_prompt_that_looks_like_yaml_stays_text() {
        for text in [
            "123",
            "1.5",
            "true",
            "null",
            "~",
            "",
            "- a",
            "resend: a",
            "{a: b}",
            "a\nb\n",
            "2026-12-21",
        ] {
            for prompt in [yours(text), yours(text).sent_again()] {
                let saved = serde_saphyr::to_string(&vec![prompt.clone()]).unwrap();
                let read: Vec<QueuedPrompt> = serde_saphyr::from_str(&saved).unwrap();
                assert_eq!(read, [prompt], "{saved}");
            }
        }
    }

    #[test]
    fn reads_an_old_go_on_with_no_prompt() {
        let read: Vec<QueuedPrompt> = serde_saphyr::from_str("- tako: Go on\n").unwrap();
        assert_eq!(read[0].text(), GO_ON);
        assert_eq!(read[0].yours(), None);
        assert_eq!(read[0].clone().for_a_new_agent_session(), read[0]);
    }

    #[test]
    fn takos_go_on_stays_takos_when_it_goes_out_again() {
        let go_on = yours("Fix the bug").going_on();
        assert_eq!(go_on.clone().sent_again(), go_on);
        assert_eq!(go_on.clone().going_on(), go_on);
    }

    #[test]
    fn a_new_agent_session_gets_your_prompt_in_place_of_go_on() {
        let go_on = yours("Fix the bug").sent_again().going_on();
        assert_eq!(go_on.text(), GO_ON);
        assert_eq!(go_on.for_a_new_agent_session().text(), "Fix the bug");
    }
}
