use std::path::{Path, PathBuf};

use agent_client_protocol::v1::schema::{
    EnvVariable, HttpHeader, McpCapabilities, McpServer, McpServerHttp, McpServerSse,
    McpServerStdio,
};
use tako_platform::secrets::{SecretError, SecretStore};
use tako_protocol::mcp_server::{AgentDelivery, DeliveryState, McpTransport};

use super::list::{Entry, Server, ServerList};
use crate::agents::env::AgentEnv;
use crate::secrets::fill::{self, FillError};

pub struct Target<'a> {
    pub agent: &'a str,
    pub capabilities: &'a McpCapabilities,
    pub env: &'a AgentEnv,
    pub home: &'a Path,
    pub store: &'a dyn SecretStore,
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
    to_acp(&server.name, planned, &server.file, target).map_err(|error| error.to_string())
}

pub fn preview(server: &Server, entry: &Entry, target: &Target<'_>) -> AgentDelivery {
    let checked =
        plan(entry, &server.file, target).and_then(|_| check_secrets(entry, &server.file, target));
    AgentDelivery {
        agent: target.agent.to_string(),
        state: if checked.is_ok() {
            DeliveryState::Sent
        } else {
            DeliveryState::LeftOut
        },
        reason: checked.err(),
    }
}

pub fn unchecked(agent: &str) -> AgentDelivery {
    AgentDelivery {
        agent: agent.to_string(),
        state: DeliveryState::Unchecked,
        reason: Some(format!("Checked when {agent} first starts.")),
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
        } => {
            check_transport(*transport, target)?;
            Ok(Planned::Remote {
                transport: *transport,
                url: url.clone(),
                headers: headers.clone(),
            })
        }
    }
}

fn check_transport(transport: McpTransport, target: &Target<'_>) -> Result<(), String> {
    let (takes, kind) = match transport {
        McpTransport::Http => (target.capabilities.http, "http"),
        McpTransport::Sse => (target.capabilities.sse, "sse"),
        McpTransport::Stdio => (true, "stdio"),
    };
    if takes {
        Ok(())
    } else {
        Err(format!(
            "Needs the MCP relay: {} doesn't take {kind} servers.",
            target.agent
        ))
    }
}

fn find_command(command: &str, file: &Path, env: &AgentEnv) -> Option<PathBuf> {
    let path = Path::new(command);
    if path.is_absolute() || path.components().count() == 1 {
        return env.find(path);
    }
    env.find(&file.parent()?.join(path))
}

fn check_secrets(entry: &Entry, file: &Path, target: &Target<'_>) -> Result<(), String> {
    let names = entry.secret_names();
    if names.is_empty() {
        return Ok(());
    }
    if !fill::is_in_tako_home(file, target.home) {
        return Err(FillError::RepoFile.to_string());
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

fn to_acp(
    name: &str,
    planned: Planned,
    file: &Path,
    target: &Target<'_>,
) -> Result<McpServer, FillError> {
    let filled = |value: &str| fill::fill(value, file, target.home, target.store);
    match planned {
        Planned::Stdio { command, args, env } => {
            let args = args
                .iter()
                .map(|arg| filled(arg))
                .collect::<Result<_, _>>()?;
            let env = env
                .iter()
                .map(|(key, value)| Ok(EnvVariable::new(key, filled(value)?)))
                .collect::<Result<_, FillError>>()?;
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
            let headers = headers
                .iter()
                .map(|(key, value)| Ok(HttpHeader::new(key, filled(value)?)))
                .collect::<Result<_, FillError>>()?;
            Ok(match transport {
                McpTransport::Sse => McpServer::Sse(McpServerSse::new(name, url).headers(headers)),
                McpTransport::Http | McpTransport::Stdio => {
                    McpServer::Http(McpServerHttp::new(name, url).headers(headers))
                }
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use serde_json::{Value, json};
    use tako_protocol::mcp_server::McpScope;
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
            let program = places.bin.path().join("postgres-mcp");
            fs::write(&program, "#!/bin/sh\n").unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            places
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
            }
        }

        fn send(&self, capabilities: &McpCapabilities) -> Value {
            let list = list::read_all(&[
                Source::global(self.home.path()),
                Source::repo(self.repo.path(), true),
            ]);
            let env = self.env();
            let target = Target {
                agent: "codex",
                capabilities,
                env: &env,
                home: self.home.path(),
                store: &self.store,
            };
            serde_json::to_value(send(&list, &target)).unwrap()
        }
    }

    fn http_only() -> McpCapabilities {
        McpCapabilities::new().http(true)
    }

    fn names(sent: &Value) -> Vec<&str> {
        sent.as_array()
            .unwrap()
            .iter()
            .map(|server| server["name"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn sends_each_transport_the_agent_takes() {
        let places = Places::new();
        places.global(json!({
            "linear": { "url": "https://mcp.linear.app/mcp" },
            "sentry": { "type": "sse", "url": "https://mcp.sentry.dev/sse" },
            "postgres": { "command": "postgres-mcp" }
        }));
        let all = McpCapabilities::new().http(true).sse(true);
        assert_eq!(names(&places.send(&all)), ["linear", "sentry", "postgres"]);
        assert_eq!(names(&places.send(&http_only())), ["linear", "postgres"]);
        assert_eq!(names(&places.send(&McpCapabilities::new())), ["postgres"]);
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
        let list = list::read_all(&[Source::global(places.home.path())]);
        let env = places.env();
        let capabilities = http_only();
        let target = Target {
            agent: "codex",
            capabilities: &capabilities,
            env: &env,
            home: places.home.path(),
            store: &places.store,
        };
        let rows: Vec<AgentDelivery> = list
            .servers
            .iter()
            .map(|server| preview(server, server.entry.as_ref().unwrap(), &target))
            .collect();
        assert_eq!(rows[0].state, DeliveryState::LeftOut);
        assert_eq!(
            rows[0].reason.as_deref(),
            Some("Needs the MCP relay: codex doesn't take sse servers.")
        );
        assert_eq!(
            rows[1].reason.as_deref(),
            Some("The secret `github-token` isn't set.")
        );
        assert_eq!(rows[2].state, DeliveryState::Sent);
        assert_eq!(places.store.reads(), 0);
        assert_eq!(list.servers[0].scope, McpScope::Global);
    }
}
