use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Debug, Default)]
pub struct SignInNeeded {
    pairs: Mutex<BTreeSet<(String, String)>>,
}

impl SignInNeeded {
    pub fn mark(&self, server: &str, agent: &str) -> bool {
        self.locked()
            .insert((server.to_string(), agent.to_string()))
    }

    pub fn clear_agent(&self, agent: &str) -> bool {
        let mut pairs = self.locked();
        let before = pairs.len();
        pairs.retain(|(_, marked)| marked != agent);
        pairs.len() != before
    }

    pub fn servers_of(&self, agent: &str) -> Vec<String> {
        self.locked()
            .iter()
            .filter(|(_, marked)| marked == agent)
            .map(|(server, _)| server.clone())
            .collect()
    }

    fn locked(&self) -> MutexGuard<'_, BTreeSet<(String, String)>> {
        self.pairs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_a_server_per_agent_until_that_agent_relays_again() {
        let needed = SignInNeeded::default();
        assert!(needed.mark("sentry", "codex"));
        assert!(!needed.mark("sentry", "codex"));
        assert!(needed.mark("sentry", "claude"));
        assert_eq!(needed.servers_of("codex"), ["sentry"]);
        assert!(needed.clear_agent("codex"));
        assert!(!needed.clear_agent("codex"));
        assert!(needed.servers_of("codex").is_empty());
        assert_eq!(needed.servers_of("claude"), ["sentry"]);
    }
}
