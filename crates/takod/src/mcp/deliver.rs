use std::path::{Path, PathBuf};

use agent_client_protocol::v1::schema::{
    EnvVariable, HttpHeader, McpCapabilities, McpServer, McpServerHttp, McpServerSse,
    McpServerStdio,
};
use tako_platform::secrets::{SecretError, SecretStore};
use tako_protocol::mcp_server::{AgentDelivery, DeliveryState, McpTransport};

use super::list::{Entry, Server, ServerList};
use super::relay::{self, Relayed, SignInReport};
use crate::agents::env::AgentEnv;
use crate::secrets::fill::{self, FillError};

pub struct Target<'a> {
    pub agent: &'a str,
    pub shown_name: &'a str,
    pub capabilities: &'a McpCapabilities,
    pub env: &'a AgentEnv,
    pub home: &'a Path,
    pub store: &'a dyn SecretStore,
    pub tako_cli: &'a Path,
    pub needs_sign_in: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Planned {
    Stdio {
        command: PathBuf,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
    Remote {
        transport: McpTransport,
        url: String,
        headers: Vec<(String, String)>,
    },
    Relayed {
        program: PathBuf,
        transport: McpTransport,
        url: String,
        headers: Vec<(String, String)>,
    },
}

pub fn send(list: &ServerList, target: &Target<'_>) -> Vec<McpServer> {
    list.servers
        .iter()
        .filter_map(|server| {
            let entry = server.entry.as_ref().ok()?;
            deliver_one(server, entry, target)
                .inspect_err(|reason| {
                    tracing::info!(
                        server = server.name,
                        agent = target.agent,
                        reason,
                        "left out an MCP server"
                    );
                })
                .ok()
        })
        .collect()
}

fn deliver_one(server: &Server, entry: &Entry, target: &Target<'_>) -> Result<McpServer, String> {
    let planned = plan(entry, &server.file, target)?;
    to_acp(server, planned, target).map_err(|error| error.to_string())
}

pub fn preview(server: &Server, entry: &Entry, target: &Target<'_>) -> AgentDelivery {
    let checked = plan(entry, &server.file, target).and_then(|planned| {
        check_secrets(server, entry, target)?;
        Ok(planned)
    });
    let (state, reason) = match checked {
        Ok(Planned::Relayed { transport, .. }) => (
            DeliveryState::Relayed,
            Some(relayed_reason(&server.name, transport, target)),
        ),
        Ok(_) => (DeliveryState::Sent, None),
        Err(reason) => (DeliveryState::LeftOut, Some(reason)),
    };
    AgentDelivery {
        agent: target.agent.to_string(),
        state,
        reason,
    }
}

pub fn unchecked(agent: &str, shown_name: &str) -> AgentDelivery {
    AgentDelivery {
        agent: agent.to_string(),
        state: DeliveryState::Unchecked,
        reason: Some(format!("Checked when {shown_name} first starts.")),
    }
}

fn relayed_reason(name: &str, transport: McpTransport, target: &Target<'_>) -> String {
    let agent = target.shown_name;
    if target.needs_sign_in.iter().any(|server| server == name) {
        format!("Needs sign-in. {agent} can reach it only with a token in its headers.")
    } else {
        format!(
            "Through the MCP relay: {agent} doesn't take {} servers.",
            kind(transport)
        )
    }
}

fn plan(entry: &Entry, file: &Path, target: &Target<'_>) -> Result<Planned, String> {
    match entry {
        Entry::Stdio { command, args, env } => Ok(Planned::Stdio {
            command: find_command(command, file, target.env)
                .ok_or_else(|| format!("Command `{command}` not found."))?,
            args: args.clone(),
            env: env.clone(),
        }),
        Entry::Remote {
            transport,
            url,
            headers,
        } if takes(*transport, target.capabilities) => Ok(Planned::Remote {
            transport: *transport,
            url: url.clone(),
            headers: headers.clone(),
        }),
        Entry::Remote {
            transport,
            url,
            headers,
        } => Ok(Planned::Relayed {
            program: relay::program(target.tako_cli)?.to_path_buf(),
            transport: *transport,
            url: url.clone(),
            headers: headers.clone(),
        }),
    }
}

fn takes(transport: McpTransport, capabilities: &McpCapabilities) -> bool {
    match transport {
        McpTransport::Http => capabilities.http,
        McpTransport::Sse => capabilities.sse,
        McpTransport::Stdio => true,
    }
}

fn kind(transport: McpTransport) -> &'static str {
    match transport {
        McpTransport::Http => "http",
        McpTransport::Sse => "sse",
        McpTransport::Stdio => "stdio",
    }
}

fn find_command(command: &str, file: &Path, env: &AgentEnv) -> Option<PathBuf> {
    let path = Path::new(command);
    if path.is_absolute() || path.components().count() == 1 {
        return env.find(path);
    }
    env.find(&file.parent()?.join(path))
}

fn check_secrets(server: &Server, entry: &Entry, target: &Target<'_>) -> Result<(), String> {
    let names = entry.secret_names();
    if names.is_empty() {
        return Ok(());
    }
    if !fill::is_in_tako_home(&server.file, target.home) {
        return Err(FillError::RepoFile(server.own).to_string());
    }
    for name in names {
        match target.store.contains(&name) {
            Ok(true) => {}
            Ok(false) | Err(SecretError::NotFound) => {
                return Err(FillError::Missing(name).to_string());
            }
            Err(error) => return Err(FillError::Store(error.to_string()).to_string()),
        }
    }
    Ok(())
}

fn to_acp(server: &Server, planned: Planned, target: &Target<'_>) -> Result<McpServer, FillError> {
    let name = server.name.as_str();
    let filled =
        |value: &str| fill::fill(value, &server.file, server.own, target.home, target.store);
    let filled_pairs = |pairs: &[(String, String)]| {
        pairs
            .iter()
            .map(|(key, value)| Ok((key.clone(), filled(value)?)))
            .collect::<Result<Vec<_>, FillError>>()
    };
    match planned {
        Planned::Stdio { command, args, env } => {
            let args = args
                .iter()
                .map(|arg| filled(arg))
                .collect::<Result<_, _>>()?;
            let env = filled_pairs(&env)?
                .into_iter()
                .map(|(key, value)| EnvVariable::new(key, value))
                .collect();
            Ok(McpServer::Stdio(
                McpServerStdio::new(name, command).args(args).env(env),
            ))
        }
        Planned::Remote {
            transport,
            url,
            headers,
        } => {
            let url = filled(&url)?;
            let headers = filled_pairs(&headers)?
                .into_iter()
                .map(|(key, value)| HttpHeader::new(key, value))
                .collect();
            Ok(match transport {
                McpTransport::Sse => McpServer::Sse(McpServerSse::new(name, url).headers(headers)),
                McpTransport::Http | McpTransport::Stdio => {
                    McpServer::Http(McpServerHttp::new(name, url).headers(headers))
                }
            })
        }
        Planned::Relayed {
            program,
            transport,
            url,
            headers,
        } => {
            let relayed = Relayed {
                name,
                transport,
                url: filled(&url)?,
                headers: filled_pairs(&headers)?,
            };
            let report = SignInReport {
                agent: target.agent,
                home: target.home,
            };
            Ok(relay::entry(&program, relayed, Some(report)))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use serde_json::{Value, json};
    use tako_protocol::repo_or_folder::RepoOrFolder;
    use tako_testkit::MemorySecretStore;

    use super::*;
    use crate::mcp::list::{self, Source};

    struct Places {
        home: tempfile::TempDir,
        repo: tempfile::TempDir,
        bin: tempfile::TempDir,
        store: MemorySecretStore,
    }

    impl Places {
        fn new() -> Places {
            let places = Places {
                home: tempfile::tempdir().unwrap(),
                repo: tempfile::tempdir().unwrap(),
                bin: tempfile::tempdir().unwrap(),
                store: MemorySecretStore::new(),
            };
            places.store.set("linear-token", "lin_123").unwrap();
            for name in ["postgres-mcp", "tako"] {
                let program = places.bin.path().join(name);
                fs::write(&program, "#!/bin/sh\n").unwrap();
                fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            }
            places
        }

        fn tako_cli(&self) -> PathBuf {
            self.bin.path().join("tako")
        }

        fn global(&self, servers: Value) {
            let text = json!({ "mcpServers": servers }).to_string();
            fs::write(self.home.path().join("mcp.json"), text).unwrap();
        }

        fn repo(&self, servers: Value) {
            let folder = self.repo.path().join(".agents");
            fs::create_dir_all(&folder).unwrap();
            fs::write(
                folder.join("mcp.json"),
                json!({ "mcpServers": servers }).to_string(),
            )
            .unwrap();
        }

        fn env(&self) -> AgentEnv {
            AgentEnv {
                path: self.bin.path().as_os_str().to_os_string(),
                ..AgentEnv::default()
            }
        }

        fn send(&self, capabilities: &McpCapabilities) -> Value {
            self.send_with(capabilities, &self.tako_cli())
        }

        fn send_with(&self, capabilities: &McpCapabilities, tako_cli: &Path) -> Value {
            let list = list::read_all(&[
                Source::global(self.home.path()),
                Source::repo(self.repo.path(), RepoOrFolder::Repo, true),
            ]);
            let env = self.env();
            let target = Target {
                agent: "codex",
                shown_name: "Codex",
                capabilities,
                env: &env,
                home: self.home.path(),
                store: &self.store,
                tako_cli,
                needs_sign_in: &[],
            };
            serde_json::to_value(send(&list, &target)).unwrap()
        }

        fn preview_all(&self, needs_sign_in: &[String]) -> Vec<AgentDelivery> {
            let list = list::read_all(&[Source::global(self.home.path())]);
            let env = self.env();
            let capabilities = http_only();
            let tako_cli = self.tako_cli();
            let target = Target {
                agent: "codex",
                shown_name: "Codex",
                capabilities: &capabilities,
                env: &env,
                home: self.home.path(),
                store: &self.store,
                tako_cli: &tako_cli,
                needs_sign_in,
            };
            list.servers
                .iter()
                .map(|server| preview(server, server.entry.as_ref().unwrap(), &target))
                .collect()
        }
    }

    fn http_only() -> McpCapabilities {
        McpCapabilities::new().http(true)
    }

    fn kinds(sent: &Value) -> Vec<(&str, &str)> {
        sent.as_array()
            .unwrap()
            .iter()
            .map(|server| {
                let kind = server["type"].as_str().unwrap_or("stdio");
                (server["name"].as_str().unwrap(), kind)
            })
            .collect()
    }

    #[test]
    fn sends_each_transport_the_agent_takes_and_relays_the_rest() {
        let places = Places::new();
        places.global(json!({
            "linear": { "url": "https://mcp.linear.app/mcp" },
            "sentry": { "type": "sse", "url": "https://mcp.sentry.dev/sse" },
            "postgres": { "command": "postgres-mcp" }
        }));
        let all = McpCapabilities::new().http(true).sse(true);
        assert_eq!(
            kinds(&places.send(&all)),
            [("linear", "http"), ("sentry", "sse"), ("postgres", "stdio")]
        );
        assert_eq!(
            kinds(&places.send(&http_only())),
            [
                ("linear", "http"),
                ("sentry", "stdio"),
                ("postgres", "stdio")
            ]
        );
        assert_eq!(
            kinds(&places.send(&McpCapabilities::new())),
            [
                ("linear", "stdio"),
                ("sentry", "stdio"),
                ("postgres", "stdio")
            ]
        );
    }

    #[test]
    fn a_relayed_server_runs_tako_mcp_relay_with_filled_headers_in_the_env() {
        let places = Places::new();
        places.global(json!({
            "linear": { "url": "https://mcp.linear.app/mcp", "headers": { "Authorization": "Bearer ${keychain:linear-token}" } },
            "sentry": { "type": "sse", "url": "https://mcp.sentry.dev/sse" }
        }));
        let sent = places.send(&McpCapabilities::new());
        assert_eq!(sent[0]["command"], json!(places.tako_cli()));
        assert_eq!(
            sent[0]["args"],
            json!(["mcp", "relay", "--http", "https://mcp.linear.app/mcp"])
        );
        assert_eq!(
            sent[0]["env"][0],
            json!({ "name": "TAKO_MCP_HEADERS", "value": "{\"Authorization\":\"Bearer lin_123\"}" })
        );
        assert_eq!(
            sent[1]["args"],
            json!(["mcp", "relay", "https://mcp.sentry.dev/sse"])
        );
        assert_eq!(
            sent[1]["env"],
            json!([
                { "name": "TAKO_MCP_SERVER", "value": "sentry" },
                { "name": "TAKO_MCP_AGENT", "value": "codex" },
                { "name": "TAKO_HOME", "value": places.home.path().display().to_string() }
            ])
        );
    }

    #[test]
    fn without_the_relay_program_a_relayed_server_is_left_out() {
        let places = Places::new();
        places.global(json!({
            "sentry": { "type": "sse", "url": "https://mcp.sentry.dev/sse" }
        }));
        let missing = places.bin.path().join("no-tako");
        assert_eq!(places.send_with(&http_only(), &missing), json!([]));
    }

    #[test]
    fn a_stdio_command_becomes_an_absolute_path_with_acp_lists() {
        let places = Places::new();
        places.global(json!({
            "postgres": { "command": "postgres-mcp", "args": ["--read-only"], "env": { "PGHOST": "localhost" } }
        }));
        let sent = places.send(&http_only());
        let command = places.bin.path().join("postgres-mcp");
        assert_eq!(
            sent[0],
            json!({
                "name": "postgres",
                "command": command,
                "args": ["--read-only"],
                "env": [{ "name": "PGHOST", "value": "localhost" }]
            })
        );
    }

    #[test]
    fn a_relative_command_starts_from_the_files_folder() {
        let places = Places::new();
        let script = places.repo.path().join(".agents/run.sh");
        places.repo(json!({ "local": { "command": "./run.sh" } }));
        fs::write(&script, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let sent = places.send(&http_only());
        assert_eq!(
            sent[0]["command"],
            json!(places.repo.path().join(".agents/./run.sh"))
        );
    }

    #[test]
    fn a_command_that_isnt_found_is_left_out() {
        let places = Places::new();
        places.global(json!({ "gone": { "command": "no-such-mcp" } }));
        assert_eq!(places.send(&http_only()), json!([]));
    }

    #[test]
    fn fills_a_keychain_value_from_the_global_file() {
        let places = Places::new();
        places.global(json!({
            "linear": { "url": "https://mcp.linear.app/mcp", "headers": { "Authorization": "Bearer ${keychain:linear-token}" } }
        }));
        let sent = places.send(&http_only());
        assert_eq!(
            sent[0]["headers"],
            json!([{ "name": "Authorization", "value": "Bearer lin_123" }])
        );
    }

    #[test]
    fn refuses_a_keychain_value_from_a_repo_file() {
        let places = Places::new();
        places.repo(json!({
            "linear": { "url": "https://mcp.linear.app/mcp", "headers": { "Authorization": "Bearer ${keychain:linear-token}" } }
        }));
        assert_eq!(places.send(&http_only()), json!([]));
        assert_eq!(places.store.reads(), 0);
    }

    #[test]
    fn previews_each_reason_without_reading_a_secret() {
        let places = Places::new();
        places.global(json!({
            "sentry": { "type": "sse", "url": "https://mcp.sentry.dev/sse" },
            "github": { "url": "https://api.example.com/mcp", "headers": { "Authorization": "${keychain:github-token}" } },
            "linear": { "url": "https://mcp.linear.app/mcp", "headers": { "Authorization": "${keychain:linear-token}" } }
        }));
        let rows = places.preview_all(&[]);
        assert_eq!(rows[0].state, DeliveryState::Relayed);
        assert_eq!(
            rows[0].reason.as_deref(),
            Some("Through the MCP relay: Codex doesn't take sse servers.")
        );
        assert_eq!(rows[1].state, DeliveryState::LeftOut);
        assert_eq!(
            rows[1].reason.as_deref(),
            Some("The secret `github-token` isn't set.")
        );
        assert_eq!(rows[2].state, DeliveryState::Sent);
        assert_eq!(places.store.reads(), 0);
    }

    #[test]
    fn a_relayed_server_that_needs_sign_in_says_so() {
        let places = Places::new();
        places.global(json!({
            "sentry": { "type": "sse", "url": "https://mcp.sentry.dev/sse" }
        }));
        let rows = places.preview_all(&["sentry".to_string()]);
        assert_eq!(rows[0].state, DeliveryState::Relayed);
        assert_eq!(
            rows[0].reason.as_deref(),
            Some("Needs sign-in. Codex can reach it only with a token in its headers.")
        );
    }
}
