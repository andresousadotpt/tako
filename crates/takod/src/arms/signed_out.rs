use agent_client_protocol::ErrorCode;

const AUTH_REQUIRED: &str = "Authentication required";

pub struct Said<'a> {
    pub agent: &'a str,
    pub shown_name: &'a str,
    pub code: i32,
    pub message: &'a str,
}

pub fn shown_message(said: &Said, known_values: &[String]) -> String {
    let message = tako_redact::redact(said.message, known_values);
    if !is_signed_out(said.code, &message) {
        return message;
    }
    tracing::warn!(agent = said.agent, message, "an agent isn't signed in");
    format!(
        "{} isn't signed in. Sign in with its own CLI.",
        said.shown_name
    )
}

fn is_signed_out(code: i32, message: &str) -> bool {
    code == ErrorCode::AUTH_REQUIRED.value() && message.starts_with(AUTH_REQUIRED)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(code: i32, message: &str) -> String {
        let said = Said {
            agent: "claude-code",
            shown_name: "Claude Code",
            code,
            message,
        };
        shown_message(&said, &[])
    }

    #[test]
    fn says_how_to_sign_in_with_or_without_the_agents_details() {
        for message in [
            "Authentication required",
            "Authentication required: workspace routing discovery unauthorized (401)",
        ] {
            assert_eq!(
                shown(-32000, message),
                "Claude Code isn't signed in. Sign in with its own CLI."
            );
        }
    }

    #[test]
    fn keeps_the_text_of_every_other_error() {
        assert_eq!(shown(-32000, "Connection closed"), "Connection closed");
        assert_eq!(
            shown(-32603, "Authentication required"),
            "Authentication required"
        );
    }
}
