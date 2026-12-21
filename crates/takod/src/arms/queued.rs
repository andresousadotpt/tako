use serde::{Deserialize, Serialize};

pub const GO_ON: &str = "Go on";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum QueuedPrompt {
    Yours(String),
    Resend { resend: String },
    Tako { tako: String },
}

impl QueuedPrompt {
    pub fn go_on() -> QueuedPrompt {
        QueuedPrompt::Tako {
            tako: GO_ON.to_string(),
        }
    }

    pub fn text(&self) -> &str {
        match self {
            QueuedPrompt::Yours(text)
            | QueuedPrompt::Resend { resend: text }
            | QueuedPrompt::Tako { tako: text } => text,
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
            QueuedPrompt::go_on(),
            yours("Add a test"),
        ];
        let text = serde_saphyr::to_string(&queue).unwrap();
        assert_eq!(text, "- resend: Fix the bug\n- tako: Go on\n- Add a test\n");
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
    fn takos_go_on_stays_takos_when_it_goes_out_again() {
        assert_eq!(QueuedPrompt::go_on().sent_again(), QueuedPrompt::go_on());
    }
}
