use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use tako_protocol::mcp_server::{McpScope, McpTransport};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::FileError;

use super::SERVER_NAME;
use crate::secrets::fill::{CLOSING, OPENING};
use crate::trust::files::MCP_FILE as REPO_FILE;
use crate::trust::links::why_tako_ignores;

pub const SERVERS_KEY: &str = "mcpServers";
const LOCAL_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Stdio {
        command: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
    Remote {
        transport: McpTransport,
        url: String,
        headers: Vec<(String, String)>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    pub scope: McpScope,
    pub own: RepoOrFolder,
    pub file: PathBuf,
    pub entry: Result<Entry, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub scope: McpScope,
    pub file: PathBuf,
    pub folder: Option<PathBuf>,
    pub own: RepoOrFolder,
    pub trusted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerList {
    pub servers: Vec<Server>,
    pub broken: Vec<FileError>,
}

impl Entry {
    pub fn transport(&self) -> McpTransport {
        match self {
            Entry::Stdio { .. } => McpTransport::Stdio,
            Entry::Remote { transport, .. } => *transport,
        }
    }

    pub fn values(&self) -> Vec<&str> {
        match self {
            Entry::Stdio { command, args, env } => std::iter::once(command)
                .chain(args)
                .chain(env.iter().map(|(_, value)| value))
                .map(String::as_str)
                .collect(),
            Entry::Remote { url, headers, .. } => std::iter::once(url)
                .chain(headers.iter().map(|(_, value)| value))
                .map(String::as_str)
                .collect(),
        }
    }

    pub fn secret_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for name in self.values().into_iter().flat_map(keychain_names) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }
}

impl Source {
    pub fn global(home: &Path) -> Source {
        Source {
            scope: McpScope::Global,
            file: home.join(crate::layout::MCP_FILE),
            folder: None,
            own: RepoOrFolder::Repo,
            trusted: true,
        }
    }

    pub fn repo(folder: &Path, own: RepoOrFolder, trusted: bool) -> Source {
        Source {
            scope: McpScope::Repo,
            file: folder.join(REPO_FILE),
            folder: Some(folder.to_path_buf()),
            own,
            trusted,
        }
    }
}

pub fn keychain_names(value: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find(OPENING) {
        let after_opening = &rest[start + OPENING.len()..];
        let Some(end) = after_opening.find(CLOSING) else {
            break;
        };
        names.push(after_opening[..end].to_string());
        rest = &after_opening[end + CLOSING.len_utf8()..];
    }
    names
}

pub fn read_all(sources: &[Source]) -> ServerList {
    let mut list = ServerList::default();
    for source in sources {
        match read_source(source) {
            Ok(servers) => list.servers.extend(servers),
            Err(error) => list.broken.push(error),
        }
    }
    mark_clashes(&mut list.servers);
    list
}

pub fn refuse_a_link_out_of_the_repo(
    folder: &Path,
    own: RepoOrFolder,
    file: &Path,
) -> Result<(), FileError> {
    match why_tako_ignores(folder, file, own) {
        Some(why) => Err(plain_error(file, &why)),
        None => Ok(()),
    }
}

fn read_source(source: &Source) -> Result<Vec<Server>, FileError> {
    if let Some(folder) = &source.folder {
        refuse_a_link_out_of_the_repo(folder, source.own, &source.file)?;
    }
    let text = match fs::read_to_string(&source.file) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(plain_error(&source.file, &error.to_string())),
    };
    let mut servers = parse(source, &text)?;
    if !source.trusted {
        for server in &mut servers {
            server.entry = Err(trust_it_first(source.own));
        }
    }
    Ok(servers)
}

pub fn parse_file(path: &Path, text: &str) -> Result<Map<String, Value>, FileError> {
    let file: Value = serde_json::from_str(text).map_err(|error| json_error(path, &error))?;
    match file.get(SERVERS_KEY) {
        None => Ok(Map::new()),
        Some(Value::Object(servers)) => Ok(servers.clone()),
        Some(_) => Err(plain_error(path, "mcpServers must be an object.")),
    }
}

fn parse(source: &Source, text: &str) -> Result<Vec<Server>, FileError> {
    let servers = parse_file(&source.file, text)?;
    Ok(servers
        .iter()
        .map(|(name, value)| Server {
            name: name.clone(),
            scope: source.scope,
            own: source.own,
            file: source.file.clone(),
            entry: check_name(name).and_then(|()| parse_entry(value)),
        })
        .collect())
}

fn trust_it_first(own: RepoOrFolder) -> String {
    format!("Trust this {} to send its servers.", own.word())
}

pub fn json_error(path: &Path, error: &serde_json::Error) -> FileError {
    FileError {
        path: path.to_path_buf(),
        line: Some(error.line() as u64),
        column: Some(error.column() as u64),
        message: error.to_string(),
    }
}

fn plain_error(path: &Path, message: &str) -> FileError {
    FileError {
        path: path.to_path_buf(),
        line: None,
        column: None,
        message: message.to_string(),
    }
}

pub fn check_name(name: &str) -> Result<(), String> {
    if name == SERVER_NAME {
        Err(format!(
            "`{SERVER_NAME}` is tako's own server. Pick another name."
        ))
    } else if name.trim().is_empty() {
        Err("A server needs a name.".to_string())
    } else {
        Ok(())
    }
}

pub fn parse_entry(value: &Value) -> Result<Entry, String> {
    let fields = value
        .as_object()
        .ok_or("A server must be an object.".to_string())?;
    match transport_of(fields)? {
        McpTransport::Stdio => Ok(Entry::Stdio {
            command: text_field(fields, "command")?.ok_or("A stdio server needs command.")?,
            args: list_field(fields, "args")?,
            env: object_field(fields, "env")?,
        }),
        transport => Ok(Entry::Remote {
            transport,
            url: checked_url(text_field(fields, "url")?)?,
            headers: object_field(fields, "headers")?,
        }),
    }
}

fn transport_of(fields: &Map<String, Value>) -> Result<McpTransport, String> {
    match fields.get("type").map(Value::as_str) {
        Some(Some("stdio")) => Ok(McpTransport::Stdio),
        Some(Some("http")) => Ok(McpTransport::Http),
        Some(Some("sse")) => Ok(McpTransport::Sse),
        Some(_) => Err("type must be stdio, http, or sse.".to_string()),
        None if fields.contains_key("command") => Ok(McpTransport::Stdio),
        None if fields.contains_key("url") => Ok(McpTransport::Http),
        None => Err("A server needs command or url.".to_string()),
    }
}

fn text_field(fields: &Map<String, Value>, name: &str) -> Result<Option<String>, String> {
    match fields.get(name) {
        None => Ok(None),
        Some(Value::String(text)) if !text.is_empty() => Ok(Some(text.clone())),
        Some(_) => Err(format!("{name} must be a string that isn't empty.")),
    }
}

fn list_field(fields: &Map<String, Value>, name: &str) -> Result<Vec<String>, String> {
    let Some(value) = fields.get(name) else {
        return Ok(Vec::new());
    };
    value
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .ok_or(format!("{name} must be a list of strings."))
}

fn object_field(fields: &Map<String, Value>, name: &str) -> Result<Vec<(String, String)>, String> {
    let Some(value) = fields.get(name) else {
        return Ok(Vec::new());
    };
    value
        .as_object()
        .and_then(|pairs| {
            pairs
                .iter()
                .map(|(key, value)| value.as_str().map(|text| (key.clone(), text.to_string())))
                .collect()
        })
        .ok_or(format!("{name} must be an object of strings."))
}

fn checked_url(url: Option<String>) -> Result<String, String> {
    let url = url.ok_or("An http or sse server needs url.")?;
    if url.starts_with("https://") || is_local_http(&url) {
        Ok(url)
    } else {
        Err("url must start with https://, or http:// to localhost.".to_string())
    }
}

fn is_local_http(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    LOCAL_HOSTS.iter().any(|host| {
        authority == *host
            || authority
                .strip_prefix(host)
                .is_some_and(|port| port.starts_with(':'))
    })
}

fn mark_clashes(servers: &mut [Server]) {
    let mut first: HashMap<String, (McpScope, PathBuf)> = HashMap::new();
    for server in servers.iter_mut() {
        if server
            .entry
            .as_ref()
            .is_err_and(|error| *error == trust_it_first(server.own))
        {
            continue;
        }
        match first.get(&server.name) {
            Some((McpScope::Global, _)) => {
                server.entry = Err(format!(
                    "Your global server `{}` has the same name.",
                    server.name
                ));
            }
            Some((McpScope::Repo, file)) => {
                server.entry = Err(format!(
                    "The server `{}` in {} has the same name.",
                    server.name,
                    file.display()
                ));
            }
            None => {
                first.insert(server.name.clone(), (server.scope, server.file.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const GLOBAL: &str = r#"{"mcpServers": {
        "linear": {"type": "http", "url": "https://mcp.linear.app/mcp", "headers": {"Authorization": "Bearer ${keychain:linear-token}"}},
        "sentry": {"type": "sse", "url": "https://mcp.sentry.dev/sse"},
        "postgres": {"command": "postgres-mcp", "args": ["--read-only"], "env": {"PGHOST": "localhost"}}
    }}"#;

    fn write(folder: &Path, path: &str, text: &str) -> PathBuf {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn global(text: &str) -> Vec<Server> {
        parse(&Source::global(Path::new("/home")), text).unwrap()
    }

    #[test]
    fn parses_each_transport() {
        let servers = global(GLOBAL);
        let transports: Vec<McpTransport> = servers
            .iter()
            .map(|server| server.entry.as_ref().unwrap().transport())
            .collect();
        assert_eq!(
            transports,
            [McpTransport::Http, McpTransport::Sse, McpTransport::Stdio]
        );
        assert_eq!(
            servers[2].entry,
            Ok(Entry::Stdio {
                command: "postgres-mcp".to_string(),
                args: vec!["--read-only".to_string()],
                env: vec![("PGHOST".to_string(), "localhost".to_string())],
            })
        );
    }

    #[test]
    fn a_bad_entry_keeps_its_error_and_the_others_still_load() {
        let servers = global(r#"{"mcpServers": {"bad": {"args": []}, "ok": {"command": "x"}}}"#);
        assert_eq!(
            servers[0].entry,
            Err("A server needs command or url.".to_string())
        );
        assert!(servers[1].entry.is_ok());
    }

    #[test]
    fn tako_is_a_reserved_name() {
        let servers = global(r#"{"mcpServers": {"tako": {"command": "x"}}}"#);
        assert!(
            servers[0]
                .entry
                .as_ref()
                .unwrap_err()
                .contains("tako's own")
        );
    }

    #[test]
    fn plain_http_works_only_to_localhost() {
        assert!(parse_entry(&json!({"url": "http://localhost:8080/mcp"})).is_ok());
        assert!(parse_entry(&json!({"url": "http://127.0.0.1/mcp"})).is_ok());
        assert!(parse_entry(&json!({"url": "http://example.com/mcp"})).is_err());
        assert!(parse_entry(&json!({"url": "http://localhost.example.com/mcp"})).is_err());
    }

    #[test]
    fn a_file_that_doesnt_parse_names_the_line_and_column() {
        let global = Source::global(Path::new("/home"));
        let error = parse(&global, "{\n  \"mcpServers\": {,\n").unwrap_err();
        assert_eq!(error.line, Some(2));
        assert!(error.column.is_some());
    }

    #[test]
    fn finds_each_keychain_name() {
        assert_eq!(
            keychain_names("${keychain:a}-and-${keychain:b}"),
            ["a".to_string(), "b".to_string()]
        );
        let linear = &global(GLOBAL)[0];
        assert_eq!(
            linear.entry.as_ref().unwrap().secret_names(),
            ["linear-token"]
        );
    }

    #[test]
    fn your_global_server_wins_a_clash_with_a_repo() {
        let home = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        write(
            home.path(),
            "mcp.json",
            r#"{"mcpServers": {"linear": {"command": "a"}}}"#,
        );
        write(
            repo.path(),
            ".agents/mcp.json",
            r#"{"mcpServers": {"linear": {"command": "b"}, "docs": {"command": "c"}}}"#,
        );
        let list = read_all(&[
            Source::global(home.path()),
            Source::repo(repo.path(), RepoOrFolder::Repo, true),
        ]);
        let names: Vec<(&str, bool)> = list
            .servers
            .iter()
            .map(|server| (server.name.as_str(), server.entry.is_ok()))
            .collect();
        assert_eq!(names, [("linear", true), ("linear", false), ("docs", true)]);
        assert_eq!(
            list.servers[1].entry,
            Err("Your global server `linear` has the same name.".to_string())
        );
    }

    #[test]
    fn the_first_repo_wins_a_clash_between_two_repos() {
        let api = tempfile::tempdir().unwrap();
        let web = tempfile::tempdir().unwrap();
        let server = r#"{"mcpServers": {"docs": {"command": "a"}}}"#;
        write(api.path(), ".agents/mcp.json", server);
        write(web.path(), ".agents/mcp.json", server);
        let list = read_all(&[
            Source::repo(api.path(), RepoOrFolder::Repo, true),
            Source::repo(web.path(), RepoOrFolder::Repo, true),
        ]);
        assert!(list.servers[0].entry.is_ok());
        assert!(
            list.servers[1]
                .entry
                .as_ref()
                .unwrap_err()
                .contains("has the same name")
        );
    }

    #[test]
    fn an_untrusted_repos_servers_are_left_out() {
        let repo = tempfile::tempdir().unwrap();
        write(
            repo.path(),
            ".agents/mcp.json",
            r#"{"mcpServers": {"docs": {"command": "a"}}}"#,
        );
        for (own, why) in [
            (RepoOrFolder::Repo, "Trust this repo to send its servers."),
            (
                RepoOrFolder::Folder,
                "Trust this folder to send its servers.",
            ),
        ] {
            let list = read_all(&[Source::repo(repo.path(), own, false)]);
            assert_eq!(list.servers[0].entry, Err(why.to_string()));
        }
    }

    #[test]
    fn a_list_behind_a_link_out_names_the_repo_or_the_folder() {
        let (repo, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::os::unix::fs::symlink(outside.path(), repo.path().join(".agents")).unwrap();
        for (own, why) in [
            (
                RepoOrFolder::Repo,
                "This link points outside the repo. tako ignores it.",
            ),
            (
                RepoOrFolder::Folder,
                "This link points outside the folder. tako ignores it.",
            ),
        ] {
            let list = read_all(&[Source::repo(repo.path(), own, true)]);
            assert_eq!(list.broken[0].message, why);
        }
    }

    #[test]
    fn a_missing_file_is_an_empty_list_and_a_broken_one_is_named() {
        let home = tempfile::tempdir().unwrap();
        let list = read_all(&[Source::global(home.path())]);
        assert_eq!(list, ServerList::default());
        write(home.path(), "mcp.json", "{");
        let list = read_all(&[Source::global(home.path())]);
        assert_eq!(list.broken.len(), 1);
    }
}
