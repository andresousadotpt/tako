use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tako_protocol::mcp_server::McpTransport;
use tokio::process::Command;
use tokio::time::timeout;

use super::list::Entry;
use crate::agents::env::AgentEnv;
use crate::agents::profile::Profile;

pub const ADD_LIMIT: Duration = Duration::from_secs(30);
const NAME: &str = "{name}";
const URL: &str = "{url}";
const COMMAND: &str = "{command}";

pub fn command_line(profile: &Profile, name: &str, entry: &Entry) -> Result<Vec<String>, String> {
    let agent = &profile.shown_name;
    if !entry.secret_names().is_empty() {
        return Err(format!(
            "This server has a Keychain value. {agent} would save your secret in plain text in its own file."
        ));
    }
    match entry {
        Entry::Stdio { env, .. } if !env.is_empty() => Err(format!(
            "{agent}'s add command takes no env. Add this server in {agent} by hand."
        )),
        Entry::Remote { headers, .. } if !headers.is_empty() => Err(format!(
            "{agent}'s add command takes no headers. Add this server in {agent} by hand."
        )),
        Entry::Stdio { command, args, .. } => {
            let template = profile
                .mcp_add
                .as_deref()
                .ok_or_else(|| format!("{agent}'s profile has no mcp_add."))?;
            let program: Vec<String> = std::iter::once(command).chain(args).cloned().collect();
            Ok(expand(template, name, "", &program))
        }
        Entry::Remote {
            transport: McpTransport::Http,
            url,
            ..
        } => {
            let template = profile
                .mcp_add_http
                .as_deref()
                .ok_or_else(|| format!("{agent}'s profile has no mcp_add_http."))?;
            Ok(expand(template, name, url, &[]))
        }
        Entry::Remote { .. } => Err(format!("{agent} has no command to add an sse server.")),
    }
}

fn expand(template: &str, name: &str, url: &str, program: &[String]) -> Vec<String> {
    template
        .split_whitespace()
        .flat_map(|word| {
            if word == COMMAND {
                program.to_vec()
            } else {
                vec![word.replace(NAME, name).replace(URL, url)]
            }
        })
        .collect()
}

pub async fn run(line: &[String], env: &AgentEnv, known_values: &[String]) -> Result<(), String> {
    let (program, args) = line
        .split_first()
        .ok_or("The add command is empty.".to_string())?;
    let found = env
        .find(Path::new(program))
        .ok_or_else(|| format!("Command `{program}` not found."))?;
    let mut command = Command::new(found);
    command
        .args(args)
        .env("PATH", &env.path)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let output = timeout(ADD_LIMIT, command.output())
        .await
        .map_err(|_| {
            format!(
                "`{program}` took more than {} seconds.",
                ADD_LIMIT.as_secs()
            )
        })?
        .map_err(|error| format!("Can't run `{program}`: {error}."))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let last_line = tako_redact::redact_last_lines(&stderr, 1, known_values);
    Err(format!("`{program}` failed: {}", last_line.trim()))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::agents::profile;

    fn codex() -> Profile {
        let text = "name: codex\nstart:\n    command: codex-acp\nmcp_add: codex mcp add {name} -- {command}\nmcp_add_http: codex mcp add {name} --url {url}\n";
        profile::parse(&PathBuf::from("codex.yaml"), text).unwrap()
    }

    fn stdio(env: Vec<(String, String)>) -> Entry {
        Entry::Stdio {
            command: "postgres-mcp".to_string(),
            args: vec!["--read-only".to_string()],
            env,
        }
    }

    fn http(header: Option<&str>) -> Entry {
        Entry::Remote {
            transport: McpTransport::Http,
            url: "https://mcp.linear.app/mcp".to_string(),
            headers: header
                .map(|value| vec![("Authorization".to_string(), value.to_string())])
                .unwrap_or_default(),
        }
    }

    #[test]
    fn a_stdio_server_gets_its_command_and_each_argument() {
        let line = command_line(&codex(), "postgres", &stdio(Vec::new())).unwrap();
        assert_eq!(
            line,
            [
                "codex",
                "mcp",
                "add",
                "postgres",
                "--",
                "postgres-mcp",
                "--read-only"
            ]
        );
    }

    #[test]
    fn an_http_server_uses_mcp_add_http() {
        let line = command_line(&codex(), "linear", &http(None)).unwrap();
        assert_eq!(
            line,
            [
                "codex",
                "mcp",
                "add",
                "linear",
                "--url",
                "https://mcp.linear.app/mcp"
            ]
        );
    }

    #[test]
    fn refuses_a_server_with_a_keychain_value() {
        let refused = command_line(
            &codex(),
            "linear",
            &http(Some("Bearer ${keychain:linear-token}")),
        );
        assert!(refused.unwrap_err().contains("Keychain value"));
        let env = vec![("TOKEN".to_string(), "${keychain:pg-token}".to_string())];
        assert!(command_line(&codex(), "postgres", &stdio(env)).is_err());
    }

    #[test]
    fn refuses_without_the_profile_field() {
        let mut profile = codex();
        profile.mcp_add_http = None;
        let refused = command_line(&profile, "linear", &http(None));
        assert_eq!(
            refused,
            Err("codex's profile has no mcp_add_http.".to_string())
        );
    }

    #[test]
    fn refuses_an_sse_server() {
        let sse = Entry::Remote {
            transport: McpTransport::Sse,
            url: "https://mcp.sentry.dev/sse".to_string(),
            headers: Vec::new(),
        };
        assert!(command_line(&codex(), "sentry", &sse).is_err());
    }
}
