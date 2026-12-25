use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tako_protocol::trust::TrustState;

use super::write::RepoEdit;
use crate::daemon::Daemon;
use crate::trust::files::{ConfigFile, Content};
use crate::trust::links::why_tako_ignores;
use crate::trust::record;
use crate::trust_methods;
use crate::yaml;

pub const RULES_FILE: [&str; 2] = [".tako", "permissions.yaml"];

#[derive(Debug, Clone, PartialEq)]
pub struct RepoRules {
    pub file: PathBuf,
    pub bytes: Option<Vec<u8>>,
    pub ignored: Option<String>,
}

pub fn trusted_folders(daemon: &Daemon, folders: &[PathBuf]) -> Vec<PathBuf> {
    folders
        .iter()
        .filter(|folder| daemon.trust().is_trusted(folder))
        .cloned()
        .collect()
}

pub fn record_own_write(daemon: &Daemon, folder: &Path, edit: &RepoEdit) -> io::Result<bool> {
    record_own_file(daemon, folder, &RULES_FILE.join("/"), edit)
}

pub fn record_own_file(
    daemon: &Daemon,
    folder: &Path,
    path: &str,
    edit: &RepoEdit,
) -> io::Result<bool> {
    let Some(known) = daemon.trust().known(folder) else {
        return Ok(false);
    };
    let Some(repo) = trust_methods::repo_now(daemon, folder, known.repo) else {
        return Ok(false);
    };
    let home = &daemon.config().home;
    let path = path.to_string();
    daemon.trust().change_records(|| match known.state {
        TrustState::Trusted => {
            record::record_own_write(home, &repo, &path, edit.before.as_deref(), &edit.after)
        }
        TrustState::None => {
            let first = ConfigFile {
                path,
                content: Content::Text(edit.after.clone()),
                agents: Vec::new(),
            };
            record::write(home, &repo, &[first]).map(|()| true)
        }
        TrustState::Untrusted | TrustState::Changed => Ok(false),
    })
}

pub fn rules_file(folder: &Path) -> PathBuf {
    RULES_FILE
        .iter()
        .fold(folder.to_path_buf(), |path, part| path.join(part))
}

pub fn read(daemon: &Daemon, folders: &[PathBuf]) -> Vec<RepoRules> {
    trusted_folders(daemon, folders)
        .iter()
        .map(|folder| {
            let file = rules_file(folder);
            let ignored = why_tako_ignores(folder, &file, daemon.trust().repo_or_folder(folder));
            let bytes = ignored.is_none().then(|| read_bytes(&file)).flatten();
            RepoRules {
                file,
                bytes,
                ignored,
            }
        })
        .collect()
}

fn read_bytes(file: &Path) -> Option<Vec<u8>> {
    match fs::read(file) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            tracing::warn!(%error, file = %file.display(), "can't read the repo's permission rules");
            None
        }
    }
}

pub fn lists(rules: &RepoRules) -> Result<Value, String> {
    let Some(bytes) = &rules.bytes else {
        return Ok(Value::Null);
    };
    let text = std::str::from_utf8(bytes).map_err(|_| "The file isn't UTF-8 text.".to_string())?;
    yaml::parse::<Value>(&rules.file, text).map_err(|error| error.message)
}
