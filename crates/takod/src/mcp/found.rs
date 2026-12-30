use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use tako_protocol::mcp_server::McpTransport;

use super::list;
use crate::agents::profile::{ConfigFormat, McpConfig};

pub const HOME_PREFIX: &str = "~/";
const ENTRY_FIELDS: [&str; 6] = ["type", "command", "args", "env", "url", "headers"];
const ENV_ALIAS: &str = "environment";
const LOCAL: &str = "local";
const REMOTE: &str = "remote";
const HEADERS_ALIAS: &str = "http_headers";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundEntry {
    pub agent: String,
    pub file: PathBuf,
    pub name: String,
    pub entry: Value,
}

impl FoundEntry {
    pub fn transport(&self) -> Option<McpTransport> {
        list::parse_entry(&self.entry)
            .ok()
            .map(|entry| entry.transport())
    }
}

pub fn read(agent: &str, configs: &[McpConfig], user_home: Option<&Path>) -> Vec<FoundEntry> {
    configs
        .iter()
        .filter_map(|config| Some((config, expand(&config.path, user_home)?)))
        .flat_map(|(config, file)| {
            servers_in(config, &file)
                .into_iter()
                .map(move |(name, value)| FoundEntry {
                    agent: agent.to_string(),
                    file: file.clone(),
                    name,
                    entry: tako_entry(&value),
                })
        })
        .collect()
}

fn expand(path: &str, user_home: Option<&Path>) -> Option<PathBuf> {
    match path.strip_prefix(HOME_PREFIX) {
        Some(rest) => Some(user_home?.join(rest)),
        None => Some(PathBuf::from(path)).filter(|path| path.is_absolute()),
    }
}

fn servers_in(config: &McpConfig, file: &Path) -> Map<String, Value> {
    let Ok(text) = fs::read_to_string(file) else {
        return Map::new();
    };
    let parsed: Option<Value> = match config.format {
        ConfigFormat::Json => serde_json::from_str(&text).ok(),
        ConfigFormat::Toml => toml::from_str(&text).ok(),
    };
    parsed
        .as_ref()
        .and_then(|value| value.pointer(&config.pointer))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn tako_entry(value: &Value) -> Value {
    let Some(fields) = value.as_object() else {
        return Value::Null;
    };
    let mut entry: Map<String, Value> = ENTRY_FIELDS
        .iter()
        .filter_map(|field| Some((field.to_string(), fields.get(*field)?.clone())))
        .collect();
    use_takos_words(&mut entry, fields);
    if let Some(headers) = fields.get(HEADERS_ALIAS) {
        entry
            .entry("headers".to_string())
            .or_insert_with(|| headers.clone());
    }
    Value::Object(entry)
}

fn use_takos_words(entry: &mut Map<String, Value>, fields: &Map<String, Value>) {
    if let Some(Value::Array(words)) = entry.get("command").cloned() {
        let mut words = words.into_iter();
        entry.insert("command".to_string(), words.next().unwrap_or_default());
        entry.insert("args".to_string(), words.collect());
    }
    let transport = match entry.get("type").and_then(Value::as_str) {
        Some(LOCAL) => "stdio",
        Some(REMOTE) => "http",
        _ => return,
    };
    entry.insert("type".to_string(), transport.into());
    if let Some(env) = fields.get(ENV_ALIAS) {
        entry
            .entry("env".to_string())
            .or_insert_with(|| env.clone());
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn config(path: &str, format: ConfigFormat, pointer: &str) -> McpConfig {
        McpConfig {
            path: path.to_string(),
            format,
            pointer: pointer.to_string(),
        }
    }

    #[test]
    fn reads_a_json_config_at_its_pointer() {
        let home = tempfile::tempdir().unwrap();
        let text = json!({ "mcpServers": { "github": { "type": "http", "url": "https://api.example.com/mcp", "oauth": {} } } });
        fs::write(home.path().join(".claude.json"), text.to_string()).unwrap();
        let configs = [config("~/.claude.json", ConfigFormat::Json, "/mcpServers")];
        let found = read("claude-code", &configs, Some(home.path()));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "github");
        assert_eq!(
            found[0].entry,
            json!({ "type": "http", "url": "https://api.example.com/mcp" })
        );
        assert_eq!(found[0].transport(), Some(McpTransport::Http));
    }

    #[test]
    fn reads_a_toml_config_with_its_headers() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join(".codex")).unwrap();
        let text = "[mcp_servers.docs]\nurl = \"https://docs.example.com/mcp\"\nhttp_headers = { X-Team = \"tako\" }\n\n[mcp_servers.postgres]\ncommand = \"postgres-mcp\"\nargs = [\"--read-only\"]\n";
        fs::write(home.path().join(".codex/config.toml"), text).unwrap();
        let configs = [config(
            "~/.codex/config.toml",
            ConfigFormat::Toml,
            "/mcp_servers",
        )];
        let found = read("codex", &configs, Some(home.path()));
        let names: Vec<&str> = found.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["docs", "postgres"]);
        assert_eq!(found[0].entry["headers"], json!({ "X-Team": "tako" }));
        assert_eq!(found[1].transport(), Some(McpTransport::Stdio));
    }

    #[test]
    fn reads_a_config_with_the_whole_command_in_one_list() {
        let home = tempfile::tempdir().unwrap();
        let text = json!({ "mcp": { "servers": {
            "files": { "type": "local", "command": ["files-mcp", "--read-only"], "environment": { "LEVEL": "1" } },
            "docs": { "type": "remote", "url": "https://docs.example.com/mcp" },
        } } });
        fs::write(home.path().join("opencode.json"), text.to_string()).unwrap();
        let configs = [config(
            "~/opencode.json",
            ConfigFormat::Json,
            "/mcp/servers",
        )];
        let found = read("opencode", &configs, Some(home.path()));
        assert_eq!(found[1].entry["type"], "http");
        assert_eq!(
            found[0].entry,
            json!({ "type": "stdio", "command": "files-mcp", "args": ["--read-only"], "env": { "LEVEL": "1" } })
        );
        assert!(found.iter().all(|entry| entry.transport().is_some()));
    }

    #[test]
    fn a_missing_file_or_home_finds_nothing() {
        let configs = [config("~/.claude.json", ConfigFormat::Json, "/mcpServers")];
        assert!(read("claude-code", &configs, None).is_empty());
        let home = tempfile::tempdir().unwrap();
        assert!(read("claude-code", &configs, Some(home.path())).is_empty());
    }
}
