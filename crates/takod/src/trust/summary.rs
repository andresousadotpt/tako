use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::trust::TrustItem;

use super::files::{self, ConfigFile, Content, MCP_FILE};
use super::shown;
use super::{change, digest};
use crate::secrets::fill::{OPENING, cant_use_keychain_values};
use crate::yaml;

pub const PERMISSIONS_FILE: &str = ".tako/permissions.yaml";
pub const RULE_LISTS: [&str; 3] = ["allow", "ask", "deny"];
pub const READ_ONLY: &str = "tako will read this.";

const KINDS: [(&str, &[&str]); 4] = [
    (".tako/bots/", &["trigger", "mode", "mcp", "permissions"]),
    (".tako/schedules/", &["cron", "run"]),
    (
        ".tako/arms/",
        &["model", "tools", "permissions", "replaces", "stage"],
    ),
    (".tako/loops/", &["stages"]),
];

pub fn item(file: &ConfigFile, own: RepoOrFolder) -> TrustItem {
    let (text, mut warnings) = match &file.content {
        Content::Text(bytes) if files::is_tako_path(&file.path) => {
            text_summary(&file.path, &String::from_utf8_lossy(bytes), own)
        }
        _ => (change::text_of(file).unwrap_or_default(), Vec::new()),
    };
    warnings.extend(change::warning(file, own));
    let lines = shown::lines(&text);
    TrustItem {
        path: PathBuf::from(&file.path),
        hash: digest::content_hash(&file.content),
        line_count: lines.len() as u32,
        lines,
        warnings,
        agents: file.agents.clone(),
    }
}

fn text_summary(path: &str, text: &str, own: RepoOrFolder) -> (String, Vec<String>) {
    let mut warnings = Vec::new();
    if text.contains(OPENING) {
        warnings.push(cant_use_keychain_values(own).to_string());
    }
    match what_runs(path, text) {
        Ok(lines) if lines.is_empty() => (READ_ONLY.to_string(), warnings),
        Ok(lines) => (lines.join("\n"), warnings),
        Err(message) => {
            warnings.push(format!("This file doesn't parse: {message}"));
            (text.to_string(), warnings)
        }
    }
}

fn what_runs(path: &str, text: &str) -> Result<Vec<String>, String> {
    if path == MCP_FILE {
        return server_lines(text);
    }
    if path == PERMISSIONS_FILE {
        return Ok(rule_lines(&parse_yaml(path, text)?));
    }
    match KINDS.iter().find(|(folder, _)| path.starts_with(folder)) {
        Some((_, fields)) => Ok(field_lines(&definition(path, text)?, fields)),
        None => Ok(Vec::new()),
    }
}

fn server_lines(text: &str) -> Result<Vec<String>, String> {
    let file: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let servers = file
        .get("mcpServers")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    Ok(servers
        .iter()
        .map(|(name, entry)| format!("{name}: {}", server_line(entry)))
        .collect())
}

fn server_line(entry: &Value) -> String {
    if let Some(url) = entry.get("url").and_then(Value::as_str) {
        return url.to_string();
    }
    let Some(command) = entry.get("command").and_then(Value::as_str) else {
        return entry.to_string();
    };
    let args = strings(entry.get("args"));
    let program = std::iter::once(command.to_string())
        .chain(args)
        .collect::<Vec<_>>()
        .join(" ");
    let env_names: Vec<String> = entry
        .get("env")
        .and_then(Value::as_object)
        .map(|env| env.keys().cloned().collect())
        .unwrap_or_default();
    if env_names.is_empty() {
        program
    } else {
        format!("{program}. Env: {}", env_names.join(", "))
    }
}

fn definition(path: &str, text: &str) -> Result<Value, String> {
    if Path::new(path)
        .extension()
        .is_some_and(|extension| extension == "md")
    {
        let split = yaml::split_frontmatter(text).map_err(|error| error.to_string())?;
        return split
            .yaml
            .map_or(Ok(Value::Null), |front| parse_yaml(path, front));
    }
    parse_yaml(path, text)
}

fn parse_yaml(path: &str, text: &str) -> Result<Value, String> {
    yaml::parse::<Value>(Path::new(path), text).map_err(|error| error.message)
}

fn field_lines(value: &Value, fields: &[&str]) -> Vec<String> {
    let Some(map) = value.as_object() else {
        return Vec::new();
    };
    fields
        .iter()
        .flat_map(|field| field_line(map, field))
        .collect()
}

fn field_line(map: &Map<String, Value>, field: &str) -> Vec<String> {
    match map.get(field) {
        None => Vec::new(),
        Some(rules) if field == "permissions" => rule_lines(rules),
        Some(value) => vec![format!("{field}: {}", shown(value))],
    }
}

fn rule_lines(rules: &Value) -> Vec<String> {
    RULE_LISTS
        .iter()
        .flat_map(|list| {
            strings(rules.get(list))
                .into_iter()
                .map(move |rule| format!("{list}: {rule}"))
        })
        .collect()
}

fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) if items.iter().all(Value::is_string) => {
            strings(Some(value)).join(", ")
        }
        other => other.to_string(),
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| item.as_str().map_or_else(|| item.to_string(), String::from))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trust::files::Ignored;

    fn item(file: &ConfigFile) -> TrustItem {
        super::item(file, RepoOrFolder::Repo)
    }

    fn text_file(path: &str, text: &str) -> ConfigFile {
        ConfigFile {
            path: path.to_string(),
            content: Content::Text(text.as_bytes().to_vec()),
            agents: Vec::new(),
        }
    }

    fn summary(path: &str, text: &str) -> TrustItem {
        item(&text_file(path, text))
    }

    #[test]
    fn lists_each_stdio_servers_command_args_and_env_names() {
        let text = r#"{"mcpServers": {"postgres": {"command": "postgres-mcp", "args": ["--read-only"], "env": {"DATABASE_URL": "postgres://localhost/api"}}}}"#;
        assert_eq!(
            summary(MCP_FILE, text).lines,
            ["postgres: postgres-mcp --read-only. Env: DATABASE_URL"]
        );
    }

    #[test]
    fn lists_each_http_servers_url() {
        let text =
            r#"{"mcpServers": {"linear": {"type": "http", "url": "https://mcp.example.com/mcp"}}}"#;
        assert_eq!(
            summary(MCP_FILE, text).lines,
            ["linear: https://mcp.example.com/mcp"]
        );
    }

    #[test]
    fn warns_about_a_keychain_value() {
        let text = r#"{"mcpServers": {"linear": {"url": "https://mcp.example.com/mcp", "headers": {"Authorization": "Bearer ${keychain:linear-token}"}}}}"#;
        let file = text_file(MCP_FILE, text);
        let warnings = |own| super::item(&file, own).warnings;
        assert_eq!(
            warnings(RepoOrFolder::Repo),
            ["Repo files can't use Keychain values."]
        );
        assert_eq!(
            warnings(RepoOrFolder::Folder),
            ["This folder's files can't use Keychain values."]
        );
    }

    #[test]
    fn lists_every_rule_with_allow_rules_first() {
        let text = "deny:\n    - run(git push *)\nallow:\n    - run(npm test *)\n";
        assert_eq!(
            summary(PERMISSIONS_FILE, text).lines,
            ["allow: run(npm test *)", "deny: run(git push *)"]
        );
    }

    #[test]
    fn lists_a_bots_trigger_mode_servers_and_rules() {
        let text = "---\nname: triage\ntrigger:\n    cron: \"0 9 * * 1\"\nmcp: [sentry]\nmode: ask\npermissions:\n    allow: [\"run(npm test *)\"]\n---\n\nTriage new issues.\n";
        assert_eq!(
            summary(".tako/bots/triage.md", text).lines,
            [
                "trigger: {\"cron\":\"0 9 * * 1\"}",
                "mode: ask",
                "mcp: sentry",
                "allow: run(npm test *)"
            ]
        );
    }

    #[test]
    fn lists_a_schedules_time_and_command() {
        let text =
            "name: stale-branches\nrun: ts-node scripts/stale-branches.ts\ncron: \"0 9 * * 1\"\n";
        assert_eq!(
            summary(".tako/schedules/stale-branches.yaml", text).lines,
            ["cron: 0 9 * * 1", "run: ts-node scripts/stale-branches.ts"]
        );
    }

    #[test]
    fn shows_an_agents_file_as_text_and_names_the_agent() {
        let found = item(&ConfigFile {
            path: ".claude/settings.json".to_string(),
            content: Content::Text(b"{\n  \"hooks\": {}\n}\n".to_vec()),
            agents: vec!["claude-code".to_string()],
        });
        assert_eq!(found.lines, ["{", "  \"hooks\": {}", "}"]);
        assert_eq!(found.line_count, 3);
        assert_eq!(found.agents, ["claude-code"]);
    }

    #[test]
    fn says_tako_reads_any_other_file() {
        assert_eq!(summary(".tako/notes.txt", "hello").lines, [READ_ONLY]);
    }

    #[test]
    fn shows_a_file_that_doesnt_parse_as_text() {
        let found = summary(MCP_FILE, "{ not json");
        assert_eq!(found.lines, ["{ not json"]);
        assert!(found.warnings[0].starts_with("This file doesn't parse"));
    }

    #[test]
    fn says_that_a_file_is_too_big_to_show() {
        let found = item(&ConfigFile {
            path: ".claude/skills/data.txt".to_string(),
            content: Content::Big {
                hash: "9ab2".to_string(),
            },
            agents: vec!["claude-code".to_string()],
        });
        assert!(found.lines.is_empty());
        assert_eq!(found.warnings, [files::TOO_BIG_TO_SHOW]);
    }

    #[test]
    fn says_why_a_file_is_ignored() {
        let found = item(&ConfigFile {
            path: ".tako/evil.yaml".to_string(),
            content: Content::Ignored(Ignored::NotAFile),
            agents: Vec::new(),
        });
        assert_eq!(found.warnings, [Ignored::NotAFile.reason()]);
    }
}
