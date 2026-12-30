use tako_protocol::agent::AgentFetching;

pub const GETTING_READY: &str = "Getting ready";
pub const SHOW_DETAILS: &str = "Show details";
pub const HIDE_DETAILS: &str = "Hide details";
pub const THEN_YOUR_MESSAGE_GOES_OUT: [&str; 2] = [
    "It opens in a terminal, and you sign in there.",
    "Then your message goes out.",
];
const ONLY_THE_FIRST_TIME: &str = "Only the first time.";
const BYTES_IN_A_MEGABYTE: u64 = 1_000_000;

pub fn getting_ready(agent: &str) -> String {
    format!("Getting {agent} ready")
}

pub fn sign_in_to(agent: &str) -> String {
    format!("Sign in to {agent}")
}

pub fn couldnt_get_ready(agent: &str) -> String {
    format!("tako couldn't get {agent} ready")
}

pub fn why_and_whats_safe(reason: &str) -> String {
    format!("{reason} Your message is safe.")
}

pub fn use_agent(agent: &str) -> String {
    format!("Use {agent}")
}

pub fn how_far(fetching: Option<&AgentFetching>) -> String {
    let megabytes = |bytes: u64| bytes / BYTES_IN_A_MEGABYTE;
    match fetching {
        None => ONLY_THE_FIRST_TIME.to_string(),
        Some(fetching) => {
            let done = megabytes(fetching.bytes);
            match fetching.total_bytes {
                Some(total) => format!("{done} of {} MB. {ONLY_THE_FIRST_TIME}", megabytes(total)),
                None => format!("{done} MB. {ONLY_THE_FIRST_TIME}"),
            }
        }
    }
}

pub fn share_done(fetching: Option<&AgentFetching>) -> f32 {
    let share = fetching.and_then(|fetching| {
        let total = fetching.total_bytes.filter(|total| *total > 0)?;
        Some(fetching.bytes as f32 / total as f32)
    });
    share.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetching(bytes: u64, total_bytes: Option<u64>) -> AgentFetching {
        AgentFetching {
            agent: "claude-code".to_string(),
            bytes,
            total_bytes,
        }
    }

    #[test]
    fn says_how_far_it_is() {
        let known = fetching(21_400_000, Some(56_000_000));
        let unknown = fetching(21_400_000, None);
        assert_eq!(how_far(None), "Only the first time.");
        assert_eq!(how_far(Some(&known)), "21 of 56 MB. Only the first time.");
        assert_eq!(how_far(Some(&unknown)), "21 MB. Only the first time.");
    }

    #[test]
    fn an_unknown_size_leaves_the_bar_empty() {
        assert_eq!(share_done(None), 0.0);
        assert_eq!(share_done(Some(&fetching(5, None))), 0.0);
        assert_eq!(share_done(Some(&fetching(5, Some(0)))), 0.0);
        assert_eq!(share_done(Some(&fetching(1, Some(4)))), 0.25);
    }
}
