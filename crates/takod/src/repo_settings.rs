use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::Value;
use tako_protocol::git_host::HostType;
use tako_protocol::storage::{FileError, KeyPath, RepoId, SettingsSetParams};

use crate::git::hooks::Hooks;
use crate::layout::SETTINGS_FILE;
use crate::settings::{Reload, SetError, SettingsStore};
use crate::trust::record::{create_folder, repo_folder};
use crate::yaml;

const GIT: &str = "git";
const HOST: &str = "host";
const BASE_REMOTE: &str = "base_remote";
const HOOKS: &str = "hooks";

static ONE_WRITE_AT_A_TIME: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitSettings {
    pub host: Option<HostType>,
    pub base_remote: Option<String>,
    pub hooks: Option<bool>,
}

pub fn read(home: &Path, repo: &RepoId) -> Result<(PathBuf, Value), FileError> {
    let path = settings_path(home, repo);
    let values = load(&path)?.snapshot().values;
    Ok((path, values))
}

pub fn write(home: &Path, repo: &RepoId, changes: &[(KeyPath, Value)]) -> Result<(), SetError> {
    write_when(home, repo, changes, |_| Ok(()))
}

pub fn write_when(
    home: &Path,
    repo: &RepoId,
    changes: &[(KeyPath, Value)],
    check: impl FnOnce(&Value) -> Result<(), SetError>,
) -> Result<(), SetError> {
    if changes.is_empty() {
        return Ok(());
    }
    change(home, repo, |values| {
        check(values)?;
        let changes = changes.iter();
        Ok(changes
            .map(|(key, value)| change_from(values, key, value))
            .collect())
    })
}

pub fn set(home: &Path, repo: &RepoId, setting: &SettingsSetParams) -> Result<(), SetError> {
    change(home, repo, |_| Ok(vec![setting.clone()]))
}

fn change(
    home: &Path,
    repo: &RepoId,
    changes: impl FnOnce(&Value) -> Result<Vec<SettingsSetParams>, SetError>,
) -> Result<(), SetError> {
    let _one_write = ONE_WRITE_AT_A_TIME
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    create_folder(&repo_folder(home, repo)).map_err(SetError::Write)?;
    let mut store = load(&settings_path(home, repo)).map_err(SetError::Broken)?;
    let changes = changes(&store.snapshot().values)?;
    store.write_together(&changes).map(drop)
}

impl GitSettings {
    pub fn git_hooks(&self) -> Hooks {
        if self.hooks == Some(true) {
            Hooks::On
        } else {
            Hooks::Off
        }
    }
}

pub fn read_git(home: &Path, repo: &RepoId) -> Result<GitSettings, FileError> {
    let (path, values) = read(home, repo)?;
    Ok(GitSettings {
        host: git_value(
            &path,
            &values,
            HOST,
            "git.host must be github, gitlab, or other.",
        )?,
        base_remote: git_value(
            &path,
            &values,
            BASE_REMOTE,
            "git.base_remote must be the name of a remote.",
        )?,
        hooks: git_value(&path, &values, HOOKS, "git.hooks must be true or false.")?,
    })
}

pub fn write_git(home: &Path, repo: &RepoId, settings: &GitSettings) -> Result<(), SetError> {
    let mut changes = Vec::new();
    if let Some(host) = settings.host {
        let name =
            serde_json::to_value(host).map_err(|error| SetError::Write(io::Error::other(error)))?;
        changes.push((git_key(HOST), name));
    }
    if let Some(remote) = &settings.base_remote {
        changes.push((git_key(BASE_REMOTE), Value::from(remote.as_str())));
    }
    if let Some(hooks) = settings.hooks {
        changes.push((git_key(HOOKS), Value::from(hooks)));
    }
    write(home, repo, &changes)
}

fn git_key(name: &str) -> KeyPath {
    vec![GIT.to_string(), name.to_string()]
}

fn settings_path(home: &Path, repo: &RepoId) -> PathBuf {
    repo_folder(home, repo).join(SETTINGS_FILE)
}

fn load(path: &Path) -> Result<SettingsStore, FileError> {
    let mut store = SettingsStore::new(path.to_path_buf());
    match store.reload() {
        Reload::Failed(error) => Err(error),
        Reload::Unchanged | Reload::Changed(_) => Ok(store),
    }
}

fn git_value<T: serde::de::DeserializeOwned>(
    path: &Path,
    values: &Value,
    name: &str,
    problem: &str,
) -> Result<Option<T>, FileError> {
    let value = values[GIT][name].clone();
    serde_json::from_value(value).map_err(|_| yaml::file_error(path, problem))
}

fn change_from(values: &Value, key: &KeyPath, value: &Value) -> SettingsSetParams {
    let shown = key.iter().fold(values, |value, name| &value[name.as_str()]);
    SettingsSetParams {
        key: key.clone(),
        value: value.clone(),
        shown: shown.clone(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn repo() -> RepoId {
        RepoId("git.example.com/acme/api".to_string())
    }

    fn home_with(text: &str) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        create_folder(&repo_folder(home.path(), &repo())).unwrap();
        fs::write(settings_path(home.path(), &repo()), text).unwrap();
        home
    }

    #[test]
    fn a_repo_with_no_file_has_no_settings() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(
            read_git(home.path(), &repo()).unwrap(),
            GitSettings::default()
        );
    }

    #[test]
    fn a_write_keeps_your_comments_and_the_other_value() {
        let home = home_with("# Work\ngit:\n    host: gitlab # self-hosted\n");
        let change = GitSettings {
            host: None,
            base_remote: Some("upstream".to_string()),
            hooks: Some(true),
        };
        write_git(home.path(), &repo(), &change).unwrap();
        let text = fs::read_to_string(settings_path(home.path(), &repo())).unwrap();
        assert!(text.starts_with("# Work\ngit:\n    host: gitlab # self-hosted\n"));
        let expected = GitSettings {
            host: Some(HostType::Gitlab),
            ..change
        };
        assert_eq!(read_git(home.path(), &repo()).unwrap(), expected);
    }

    #[test]
    fn when_one_change_fails_none_is_saved() {
        let text = "git:\n    host: gitlab\n    hooks: true\n";
        let home = home_with(text);
        let under_a_value = vec![GIT.to_string(), HOOKS.to_string(), "all".to_string()];
        let changes = [
            (git_key(HOST), Value::from("other")),
            (under_a_value, Value::from(true)),
        ];
        assert!(write(home.path(), &repo(), &changes).is_err());
        let path = settings_path(home.path(), &repo());
        assert_eq!(fs::read_to_string(path).unwrap(), text);
    }

    #[test]
    fn a_write_makes_the_file_and_its_folder() {
        let home = tempfile::tempdir().unwrap();
        let settings = GitSettings {
            host: Some(HostType::Other),
            base_remote: Some("origin".to_string()),
            hooks: None,
        };
        write_git(home.path(), &repo(), &settings).unwrap();
        assert_eq!(read_git(home.path(), &repo()).unwrap(), settings);
    }

    #[test]
    fn a_wrong_value_or_broken_yaml_names_the_file() {
        for text in [
            "git:\n    host: gitea\n",
            "git:\n    hooks: sometimes\n",
            "git: [\n",
        ] {
            let home = home_with(text);
            let error = read_git(home.path(), &repo()).unwrap_err();
            assert_eq!(error.path, settings_path(home.path(), &repo()));
        }
    }
}
