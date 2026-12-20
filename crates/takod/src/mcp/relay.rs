use std::path::{Path, PathBuf};

use agent_client_protocol::v1::schema::{EnvVariable, McpServer, McpServerStdio};
use serde_json::{Map, Value};
use tako_protocol::home::HOME_VARIABLE;
use tako_protocol::mcp_server::{
    McpTransport, RELAY_AGENT_VARIABLE, RELAY_ARGS, RELAY_HEADERS_VARIABLE, RELAY_HTTP_FLAG,
    RELAY_SERVER_VARIABLE,
};

use crate::agents::env::is_executable;

pub const TAKO_CLI: &str = "tako";

pub struct Relayed<'a> {
    pub name: &'a str,
    pub transport: McpTransport,
    pub url: String,
    pub headers: Vec<(String, String)>,
}

pub struct SignInReport<'a> {
    pub agent: &'a str,
    pub home: &'a Path,
}

pub fn program(tako_cli: &Path) -> Result<&Path, String> {
    if is_executable(tako_cli) {
        Ok(tako_cli)
    } else {
        Err(format!(
            "Can't find the MCP relay: no `{TAKO_CLI}` program at {}.",
            tako_cli.display()
        ))
    }
}

pub fn next_to_takod() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|takod| takod.parent().map(|folder| folder.join(TAKO_CLI)))
        .unwrap_or_else(|| PathBuf::from(TAKO_CLI))
}

pub fn entry(program: &Path, relayed: Relayed<'_>, report: Option<SignInReport<'_>>) -> McpServer {
    let env = headers_variable(&relayed.headers)
        .into_iter()
        .chain(
            report
                .into_iter()
                .flat_map(|report| report_variables(relayed.name, &report)),
        )
        .collect();
    McpServer::Stdio(
        McpServerStdio::new(relayed.name, program)
            .args(args(relayed.transport, relayed.url))
            .env(env),
    )
}

fn args(transport: McpTransport, url: String) -> Vec<String> {
    let flag = (transport == McpTransport::Http).then_some(RELAY_HTTP_FLAG);
    RELAY_ARGS
        .into_iter()
        .chain(flag)
        .map(str::to_string)
        .chain([url])
        .collect()
}

fn headers_variable(headers: &[(String, String)]) -> Option<EnvVariable> {
    if headers.is_empty() {
        return None;
    }
    let object: Map<String, Value> = headers
        .iter()
        .map(|(name, value)| (name.clone(), Value::String(value.clone())))
        .collect();
    Some(EnvVariable::new(
        RELAY_HEADERS_VARIABLE,
        Value::Object(object).to_string(),
    ))
}

fn report_variables(server: &str, report: &SignInReport<'_>) -> [EnvVariable; 3] {
    [
        EnvVariable::new(RELAY_SERVER_VARIABLE, server),
        EnvVariable::new(RELAY_AGENT_VARIABLE, report.agent),
        EnvVariable::new(HOME_VARIABLE, report.home.display().to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn relayed(transport: McpTransport, headers: Vec<(String, String)>) -> Relayed<'static> {
        Relayed {
            name: "sentry",
            transport,
            url: "https://mcp.example.com/sse".to_string(),
            headers,
        }
    }

    #[test]
    fn an_sse_server_becomes_tako_mcp_relay_with_its_headers_in_the_env() {
        let headers = vec![("Authorization".to_string(), "Bearer tok".to_string())];
        let report = SignInReport {
            agent: "codex",
            home: Path::new("/tmp/tako"),
        };
        let entry = entry(
            Path::new("/app/tako"),
            relayed(McpTransport::Sse, headers),
            Some(report),
        );
        assert_eq!(
            serde_json::to_value(entry).unwrap(),
            json!({
                "name": "sentry",
                "command": "/app/tako",
                "args": ["mcp", "relay", "https://mcp.example.com/sse"],
                "env": [
                    { "name": "TAKO_MCP_HEADERS", "value": "{\"Authorization\":\"Bearer tok\"}" },
                    { "name": "TAKO_MCP_SERVER", "value": "sentry" },
                    { "name": "TAKO_MCP_AGENT", "value": "codex" },
                    { "name": "TAKO_HOME", "value": "/tmp/tako" }
                ]
            })
        );
    }

    #[test]
    fn an_http_server_gets_the_http_flag_and_no_headers_variable_when_it_has_none() {
        let entry = entry(
            Path::new("/app/tako"),
            relayed(McpTransport::Http, Vec::new()),
            None,
        );
        let value = serde_json::to_value(entry).unwrap();
        assert_eq!(
            value["args"],
            json!(["mcp", "relay", "--http", "https://mcp.example.com/sse"])
        );
        assert_eq!(value["env"], json!([]));
    }

    #[test]
    fn a_missing_program_says_where_tako_looked() {
        let missing = Path::new("/no/such/folder/tako");
        assert_eq!(
            program(missing).unwrap_err(),
            "Can't find the MCP relay: no `tako` program at /no/such/folder/tako."
        );
    }
}
