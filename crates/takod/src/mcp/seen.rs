use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use agent_client_protocol::v1::schema::McpCapabilities;

#[derive(Debug, Default)]
pub struct SeenCapabilities {
    by_agent: Mutex<HashMap<String, McpCapabilities>>,
}

impl SeenCapabilities {
    pub fn remember(&self, agent: &str, capabilities: &McpCapabilities) -> bool {
        let previous = self
            .locked()
            .insert(agent.to_string(), capabilities.clone());
        previous.as_ref() != Some(capabilities)
    }

    pub fn of(&self, agent: &str) -> Option<McpCapabilities> {
        self.locked().get(agent).cloned()
    }

    fn locked(&self) -> MutexGuard<'_, HashMap<String, McpCapabilities>> {
        self.by_agent.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_when_an_agents_capabilities_change() {
        let seen = SeenCapabilities::default();
        let http = McpCapabilities::new().http(true);
        assert!(seen.of("codex").is_none());
        assert!(seen.remember("codex", &http));
        assert!(!seen.remember("codex", &http));
        assert!(seen.remember("codex", &McpCapabilities::new()));
        assert_eq!(seen.of("codex"), Some(McpCapabilities::new()));
    }
}
