use std::path::PathBuf;

use tako_protocol::Client;
use tako_protocol::home;
use tako_protocol::types::ClientKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInReport {
    pub home: PathBuf,
    pub server: String,
    pub agent: String,
}

impl SignInReport {
    pub fn from_values(
        home: Option<PathBuf>,
        server: Option<String>,
        agent: Option<String>,
    ) -> Option<SignInReport> {
        let filled = |value: Option<String>| value.filter(|text| !text.is_empty());
        Some(SignInReport {
            home: home?,
            server: filled(server)?,
            agent: filled(agent)?,
        })
    }

    pub fn send(&self) {
        let Ok(client) = Client::connect(&home::socket_path(&self.home)) else {
            return;
        };
        if client.hello(ClientKind::Cli).is_ok() {
            let _ = client.report_mcp_sign_in(&self.server, &self.agent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_a_home_a_server_and_an_agent() {
        let home = Some(PathBuf::from("/tmp/tako"));
        let report = SignInReport::from_values(
            home.clone(),
            Some("sentry".to_string()),
            Some("codex".to_string()),
        );
        assert_eq!(report.unwrap().server, "sentry");
        assert!(SignInReport::from_values(home.clone(), None, Some("codex".to_string())).is_none());
        assert!(
            SignInReport::from_values(home, Some("sentry".to_string()), Some(String::new()))
                .is_none()
        );
    }
}
