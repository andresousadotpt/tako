use std::path::{Path, PathBuf};

use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::{FileCheckResult, FileError};

use super::list::{self, Entry, Server, Source};
use crate::file_methods::error_at;
use crate::secrets::fill::{self, FillError, OPENING};
use crate::secrets::is_valid_name;

const KEYCHAIN_IN_ARGS: &str =
    "a Keychain value in args shows to other programs on your Mac. Put it in env.";

pub fn check(home: &Path, folders: &[(PathBuf, RepoOrFolder)], found: &mut FileCheckResult) {
    let sources: Vec<Source> = std::iter::once(Source::global(home))
        .chain(
            folders
                .iter()
                .map(|(folder, own)| Source::repo(folder, *own, true)),
        )
        .collect();
    found.checked.extend(
        sources
            .iter()
            .filter(|source| source.file.exists())
            .map(|source| source.file.clone()),
    );
    let servers = list::read_all(&sources);
    found.errors.extend(servers.broken);
    for server in &servers.servers {
        match &server.entry {
            Err(message) => found.errors.push(at_server(server, message)),
            Ok(entry) => check_keychain_values(home, server, entry, found),
        }
    }
}

fn check_keychain_values(home: &Path, server: &Server, entry: &Entry, found: &mut FileCheckResult) {
    let names = entry.secret_names();
    if names.is_empty() {
        return;
    }
    if !fill::is_in_tako_home(&server.file, home) {
        let message = FillError::RepoFile(server.own).to_string();
        found.errors.push(at_server(server, &message));
        return;
    }
    for name in names.into_iter().filter(|name| !is_valid_name(name)) {
        let message = FillError::BadName(name).to_string();
        found.errors.push(at_server(server, &message));
    }
    if let Entry::Stdio { args, .. } = entry
        && args.iter().any(|arg| arg.contains(OPENING))
    {
        found.warnings.push(at_server(server, KEYCHAIN_IN_ARGS));
    }
}

fn at_server(server: &Server, message: &str) -> FileError {
    let key = format!("\"{}\"", server.name);
    error_at(&server.file, &key, format!("{}: {message}", server.name))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::layout;
    use crate::trust::files::MCP_FILE;

    struct Checked {
        found: FileCheckResult,
        _home: tempfile::TempDir,
        _repo: tempfile::TempDir,
    }

    fn checked(yours: &str, repo_file: Option<&str>) -> Checked {
        checked_in(RepoOrFolder::Repo, yours, repo_file)
    }

    fn checked_in(own: RepoOrFolder, yours: &str, repo_file: Option<&str>) -> Checked {
        let home = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        fs::write(home.path().join(layout::MCP_FILE), yours).unwrap();
        if let Some(text) = repo_file {
            let file = repo.path().join(MCP_FILE);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let mut found = FileCheckResult::default();
        check(home.path(), &[(repo.path().to_path_buf(), own)], &mut found);
        Checked {
            found,
            _home: home,
            _repo: repo,
        }
    }

    #[test]
    fn good_servers_have_no_problems() {
        let checked = checked(
            r#"{ "mcpServers": { "linear": { "command": "npx", "env": { "TOKEN": "${keychain:linear}" } } } }"#,
            Some(r#"{ "mcpServers": { "docs": { "url": "https://example.com/mcp" } } }"#),
        );
        assert_eq!(checked.found.checked.len(), 2);
        assert!(
            checked.found.errors.is_empty(),
            "{:?}",
            checked.found.errors
        );
        assert!(checked.found.warnings.is_empty());
    }

    #[test]
    fn a_bad_server_shows_its_line_and_name() {
        let checked = checked(
            "{\n  \"mcpServers\": {\n    \"docs\": { \"url\": \"http://example.com\" }\n  }\n}\n",
            None,
        );
        let error = &checked.found.errors[0];
        assert_eq!((error.line, error.column), (Some(3), Some(5)));
        assert!(
            error.message.starts_with("docs: url must"),
            "{}",
            error.message
        );
    }

    #[test]
    fn tako_is_a_reserved_name() {
        let checked = checked(r#"{ "mcpServers": { "tako": { "command": "x" } } }"#, None);
        assert!(
            checked.found.errors[0]
                .message
                .contains("tako's own server")
        );
    }

    #[test]
    fn a_file_that_doesnt_parse_shows_where() {
        let checked = checked("{\n  \"mcpServers\": \n", None);
        assert!(checked.found.errors[0].line.is_some());
    }

    #[test]
    fn a_keychain_value_in_a_repo_file_is_an_error() {
        let servers = r#"{ "mcpServers": { "linear": { "command": "npx", "env": { "T": "${keychain:linear}" } } } }"#;
        for (own, why) in [
            (RepoOrFolder::Repo, "Repo files can't use Keychain values."),
            (
                RepoOrFolder::Folder,
                "This folder's files can't use Keychain values.",
            ),
        ] {
            let checked = checked_in(own, "{}", Some(servers));
            let message = &checked.found.errors[0].message;
            assert!(message.contains(why), "{message}");
        }
    }

    #[test]
    fn a_bad_keychain_name_is_an_error() {
        let checked = checked(
            r#"{ "mcpServers": { "linear": { "command": "npx", "env": { "T": "${keychain:bad name}" } } } }"#,
            None,
        );
        assert!(checked.found.errors[0].message.contains("`bad name`"));
    }

    #[test]
    fn a_keychain_value_in_args_is_a_warning() {
        let checked = checked(
            r#"{ "mcpServers": { "linear": { "command": "npx", "args": ["--token", "${keychain:linear}"] } } }"#,
            None,
        );
        assert!(checked.found.errors.is_empty());
        assert!(checked.found.warnings[0].message.contains("Put it in env"));
    }
}
