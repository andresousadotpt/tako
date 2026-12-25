use std::fmt;
use std::fs;
use std::path::Path;

use tako_platform::secrets::{SecretError, SecretStore};
use tako_protocol::repo_or_folder::RepoOrFolder;

use super::is_valid_name;
use crate::scratch::SCRATCH;
use crate::worktrees::WORKTREES;

pub const OPENING: &str = "${keychain:";
pub const CLOSING: char = '}';

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FillError {
    RepoFile(RepoOrFolder),
    BadName(String),
    Missing(String),
    Store(String),
}

impl fmt::Display for FillError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FillError::RepoFile(own) => write!(
                formatter,
                "{} Move this server to `~/.tako/mcp.json`.",
                cant_use_keychain_values(*own)
            ),
            FillError::BadName(name) => {
                write!(formatter, "`{name}` isn't a secret name tako can use.")
            }
            FillError::Missing(name) => write!(formatter, "The secret `{name}` isn't set."),
            FillError::Store(reason) => formatter.write_str(reason),
        }
    }
}

impl std::error::Error for FillError {}

pub fn cant_use_keychain_values(own: RepoOrFolder) -> &'static str {
    match own {
        RepoOrFolder::Repo => "Repo files can't use Keychain values.",
        RepoOrFolder::Folder => "This folder's files can't use Keychain values.",
    }
}

pub fn fill(
    value: &str,
    origin: &Path,
    own: RepoOrFolder,
    home: &Path,
    store: &dyn SecretStore,
) -> Result<String, FillError> {
    if !value.contains(OPENING) {
        return Ok(value.to_string());
    }
    if !is_in_tako_home(origin, home) {
        return Err(FillError::RepoFile(own));
    }
    replace_each(value, store)
}

pub fn is_in_tako_home(origin: &Path, home: &Path) -> bool {
    let (Ok(origin), Ok(home)) = (fs::canonicalize(origin), fs::canonicalize(home)) else {
        return false;
    };
    let arms_write_there = [WORKTREES, SCRATCH]
        .iter()
        .any(|folder| origin.starts_with(home.join(folder)));
    origin.starts_with(&home) && !arms_write_there
}

fn replace_each(value: &str, store: &dyn SecretStore) -> Result<String, FillError> {
    let mut filled = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find(OPENING) {
        filled.push_str(&rest[..start]);
        let after_opening = &rest[start + OPENING.len()..];
        let Some(end) = after_opening.find(CLOSING) else {
            return Err(FillError::BadName(after_opening.to_string()));
        };
        filled.push_str(&secret(&after_opening[..end], store)?);
        rest = &after_opening[end + CLOSING.len_utf8()..];
    }
    filled.push_str(rest);
    Ok(filled)
}

fn secret(name: &str, store: &dyn SecretStore) -> Result<String, FillError> {
    if !is_valid_name(name) {
        return Err(FillError::BadName(name.to_string()));
    }
    store.value(name).map_err(|error| match error {
        SecretError::NotFound => FillError::Missing(name.to_string()),
        other => FillError::Store(other.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;

    use tako_testkit::MemorySecretStore;

    use super::*;

    struct Places {
        home: tempfile::TempDir,
        repo: tempfile::TempDir,
        store: MemorySecretStore,
    }

    impl Places {
        fn new() -> Places {
            let store = MemorySecretStore::new();
            store.set("linear-token", "lin_123").unwrap();
            Places {
                home: tempfile::tempdir().unwrap(),
                repo: tempfile::tempdir().unwrap(),
                store,
            }
        }

        fn file_in_home(&self) -> PathBuf {
            let path = self.home.path().join("mcp.json");
            fs::write(&path, "{}").unwrap();
            path
        }

        fn file_in_repo(&self) -> PathBuf {
            let folder = self.repo.path().join(".agents");
            fs::create_dir_all(&folder).unwrap();
            let path = folder.join("mcp.json");
            fs::write(&path, "{}").unwrap();
            path
        }

        fn fill_from(&self, origin: &Path, value: &str) -> Result<String, FillError> {
            let own = RepoOrFolder::Repo;
            fill(value, origin, own, self.home.path(), &self.store)
        }
    }

    #[test]
    fn fills_a_value_in_a_global_file_anywhere_in_the_string() {
        let places = Places::new();
        let filled = places.fill_from(&places.file_in_home(), "Bearer ${keychain:linear-token}");
        assert_eq!(filled.unwrap(), "Bearer lin_123");
    }

    #[test]
    fn leaves_a_value_with_no_keychain_name_as_it_is() {
        let places = Places::new();
        let filled = places.fill_from(&places.file_in_repo(), "--read-only");
        assert_eq!(filled.unwrap(), "--read-only");
    }

    #[test]
    fn refuses_a_keychain_value_in_a_repo_file() {
        let places = Places::new();
        let filled = places.fill_from(&places.file_in_repo(), "${keychain:linear-token}");
        assert_eq!(filled, Err(FillError::RepoFile(RepoOrFolder::Repo)));
        assert_eq!(places.store.reads(), 0);
    }

    #[test]
    fn a_refusal_names_the_repo_or_the_folder() {
        assert_eq!(
            FillError::RepoFile(RepoOrFolder::Repo).to_string(),
            "Repo files can't use Keychain values. Move this server to `~/.tako/mcp.json`."
        );
        assert_eq!(
            FillError::RepoFile(RepoOrFolder::Folder).to_string(),
            "This folder's files can't use Keychain values. Move this server to `~/.tako/mcp.json`."
        );
    }

    #[test]
    fn refuses_a_link_from_the_home_to_a_repo_file() {
        let places = Places::new();
        let link = places.home.path().join("mcp.json");
        symlink(places.file_in_repo(), &link).unwrap();
        let filled = places.fill_from(&link, "${keychain:linear-token}");
        assert_eq!(filled, Err(FillError::RepoFile(RepoOrFolder::Repo)));
    }

    #[test]
    fn refuses_a_file_where_arms_write() {
        let places = Places::new();
        for folder in ["worktrees/local/abc/api/fake-1", "scratch/session"] {
            let folder = places.home.path().join(folder);
            fs::create_dir_all(&folder).unwrap();
            let file = folder.join("mcp.json");
            fs::write(&file, "{}").unwrap();
            let filled = places.fill_from(&file, "${keychain:linear-token}");
            assert_eq!(filled, Err(FillError::RepoFile(RepoOrFolder::Repo)));
        }
    }

    #[test]
    fn names_a_missing_secret() {
        let places = Places::new();
        let filled = places.fill_from(&places.file_in_home(), "${keychain:sentry-token}");
        assert_eq!(filled, Err(FillError::Missing("sentry-token".to_string())));
        assert_eq!(
            filled.unwrap_err().to_string(),
            "The secret `sentry-token` isn't set."
        );
    }

    #[test]
    fn passes_on_the_keychains_refusal() {
        let places = Places::new();
        places
            .store
            .fail_next(SecretError::Refused("User canceled".to_string()));
        let filled = places.fill_from(&places.file_in_home(), "${keychain:linear-token}");
        assert_eq!(filled, Err(FillError::Store("User canceled".to_string())));
    }

    #[test]
    fn refuses_a_name_the_secret_store_cant_hold() {
        let places = Places::new();
        let filled = places.fill_from(&places.file_in_home(), "${keychain:a b}");
        assert_eq!(filled, Err(FillError::BadName("a b".to_string())));
    }
}
