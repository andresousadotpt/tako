use agent_client_protocol::ErrorCode;
use tako_protocol::code;

const AUTH_REQUIRED: &str = "Authentication required";

pub struct Said<'a> {
    pub agent: &'a str,
    pub shown_name: &'a str,
    pub code: i32,
    pub message: &'a str,
}

pub struct Shown {
    pub code: i32,
    pub message: String,
}

pub fn shown(said: &Said, known_values: &[String]) -> Shown {
    let message = tako_redact::redact(said.message, known_values);
    if !is_signed_out(said.code, &message) {
        return Shown {
            code: said.code,
            message,
        };
    }
    tracing::warn!(agent = said.agent, message, "an agent isn't signed in");
    Shown {
        code: code::AGENT_SIGNED_OUT,
        message: format!(
            "{} isn't signed in. Sign in with its own CLI.",
            said.shown_name
        ),
    }
}

fn is_signed_out(code: i32, message: &str) -> bool {
    code == ErrorCode::AUTH_REQUIRED.value() && message.starts_with(AUTH_REQUIRED)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown_text(code: i32, message: &str) -> String {
        let said = Said {
            agent: "claude-code",
            shown_name: "Claude Code",
            code,
            message,
        };
        shown(&said, &[]).message
    }

    #[test]
    fn says_how_to_sign_in_with_or_without_the_agents_details() {
        for message in [
            "Authentication required",
            "Authentication required: workspace routing discovery unauthorized (401)",
        ] {
            assert_eq!(
                shown_text(-32000, message),
                "Claude Code isn't signed in. Sign in with its own CLI."
            );
        }
    }

    #[test]
    fn keeps_the_text_of_every_other_error() {
        assert_eq!(shown_text(-32000, "Connection closed"), "Connection closed");
        assert_eq!(
            shown_text(-32603, "Authentication required"),
            "Authentication required"
        );
    }
}
