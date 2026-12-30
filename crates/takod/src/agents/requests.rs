use serde::Deserialize;

pub const SERVER_SLOT: &str = "{srv}";
pub const TOOL_SLOT: &str = "{tool}";

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requests {
    #[serde(default)]
    pub command: Vec<String>,
    #[serde(default)]
    pub title_is_command: bool,
    #[serde(default)]
    pub url: Vec<String>,
    #[serde(default)]
    pub host: Vec<String>,
    pub mcp: Option<McpRequests>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpRequests {
    pub server: Option<String>,
    pub tool: Option<String>,
    pub name: Option<String>,
    pub pattern: Option<String>,
}

pub fn check(requests: &Requests) -> Result<(), String> {
    let mcp_pointers = requests
        .mcp
        .iter()
        .flat_map(|mcp| [&mcp.server, &mcp.tool, &mcp.name].into_iter().flatten());
    let pointers = requests
        .command
        .iter()
        .chain(&requests.url)
        .chain(&requests.host)
        .chain(mcp_pointers);
    for pointer in pointers {
        check_pointer(pointer)?;
    }
    requests.mcp.as_ref().map_or(Ok(()), check_mcp)
}

fn check_pointer(pointer: &str) -> Result<(), String> {
    if pointer.starts_with('/') {
        Ok(())
    } else {
        Err(format!(
            "requests holds {pointer:?}. A JSON Pointer starts with /, like /rawInput/command."
        ))
    }
}

fn check_mcp(mcp: &McpRequests) -> Result<(), String> {
    match (&mcp.tool, &mcp.name, &mcp.pattern) {
        (Some(_), None, None) if mcp.server.is_some() => Ok(()),
        (None, Some(_), Some(pattern)) if pattern.contains(TOOL_SLOT) => Ok(()),
        (None, Some(_), Some(_)) => Err(format!("requests.mcp.pattern needs {TOOL_SLOT}.")),
        _ => Err(
            "requests.mcp needs server and tool, or name and pattern, like mcp__{srv}__{tool}."
                .to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mcp(
        server: Option<&str>,
        tool: Option<&str>,
        name: Option<&str>,
        pattern: Option<&str>,
    ) -> Requests {
        Requests {
            mcp: Some(McpRequests {
                server: server.map(String::from),
                tool: tool.map(String::from),
                name: name.map(String::from),
                pattern: pattern.map(String::from),
            }),
            ..Requests::default()
        }
    }

    #[test]
    fn a_pointer_must_start_with_a_slash() {
        let requests = Requests {
            command: vec!["rawInput/command".to_string()],
            ..Requests::default()
        };
        assert!(check(&requests).unwrap_err().contains("JSON Pointer"));
    }

    #[test]
    fn mcp_takes_server_and_tool_or_a_name_and_pattern() {
        assert!(check(&mcp(Some("/s"), Some("/t"), None, None)).is_ok());
        assert!(
            check(&mcp(
                Some("/s"),
                None,
                Some("/n"),
                Some("mcp__{srv}__{tool}")
            ))
            .is_ok()
        );
        assert!(check(&mcp(None, None, Some("/n"), Some("mcp__{srv}"))).is_err());
        assert!(check(&mcp(None, Some("/t"), None, None)).is_err());
    }
}
