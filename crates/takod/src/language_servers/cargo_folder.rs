use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_platform::sandbox::PathRule;
use tako_protocol::storage::RepoId;

use crate::daemon::Daemon;
use crate::sessions::file::SessionFile;
use crate::trust::record::create_folder;

pub const CARGO_FOLDERS: &str = "cargo";
const LIBRARIES: &str = "registry";
const GIT_LIBRARIES: &str = "git";
const CARGOS_OWN_FILES: [&str; 6] = [
    ".package-cache",
    ".package-cache-mutate",
    ".global-cache",
    ".global-cache-journal",
    ".global-cache-shm",
    ".global-cache-wal",
];

pub fn create(tako_home: &Path, repo: &RepoId) -> io::Result<PathBuf> {
    let folder = tako_home.join(CARGO_FOLDERS).join(&repo.0);
    create_folder(&folder.join(LIBRARIES))?;
    create_folder(&folder.join(GIT_LIBRARIES))?;
    Ok(folder)
}

pub fn writes(folder: &Path) -> Vec<PathRule> {
    let libraries = [LIBRARIES, GIT_LIBRARIES].map(|name| PathRule::Folder(folder.join(name)));
    let files = CARGOS_OWN_FILES.map(|name| PathRule::File(folder.join(name)));
    libraries.into_iter().chain(files).collect()
}

pub async fn remove_unused(daemon: &Arc<Daemon>, deleted: &SessionFile) {
    let used: BTreeSet<RepoId> = daemon
        .list_repos()
        .repos
        .into_iter()
        .map(|listed| listed.repo)
        .collect();
    let folders: Vec<PathBuf> = deleted
        .repos
        .iter()
        .filter(|entry| !used.contains(&entry.repo))
        .filter_map(|entry| fs::canonicalize(&entry.folder).ok())
        .collect();
    daemon.language_servers().hold(&folders).await;
    let all = daemon.config().home.join(CARGO_FOLDERS);
    let removed = tokio::task::spawn_blocking(move || keep_only(&all, &used)).await;
    if let Err(error) = removed.map_err(io::Error::from).flatten() {
        tracing::warn!(?error, "can't remove the Cargo folders of old repos");
    }
    daemon.language_servers().forget(&folders);
}

fn keep_only(all: &Path, used: &BTreeSet<RepoId>) -> io::Result<()> {
    for folder in cargo_folders_in(all)? {
        let is_used = used.iter().any(|repo| folder == all.join(&repo.0));
        if !is_used {
            fs::remove_dir_all(&folder)?;
        }
    }
    Ok(())
}

fn cargo_folders_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    if folder.join(LIBRARIES).is_dir() && folder.join(GIT_LIBRARIES).is_dir() {
        return Ok(vec![folder.to_path_buf()]);
    }
    let mut found = Vec::new();
    for inside in folders_in(folder)? {
        found.extend(cargo_folders_in(&inside)?);
    }
    Ok(found)
}

pub fn folders_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut folders = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            folders.push(entry.path());
        }
    }
    Ok(folders)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(id: &str) -> RepoId {
        RepoId(id.to_string())
    }

    #[test]
    fn only_the_folders_of_used_repos_stay() {
        let home = tempfile::tempdir().unwrap();
        let api = create(home.path(), &repo("git.example.com/acme/api")).unwrap();
        let web = create(home.path(), &repo("git.example.com/acme/web")).unwrap();
        let old = create(home.path(), &repo("local/abc")).unwrap();
        fs::write(old.join(LIBRARIES).join("a.crate"), "library").unwrap();
        let used = BTreeSet::from([repo("git.example.com/acme/api")]);
        keep_only(&home.path().join(CARGO_FOLDERS), &used).unwrap();
        assert!(api.is_dir());
        assert!(!web.exists());
        assert!(!old.exists());
    }

    #[test]
    fn no_folder_yet_is_no_error() {
        let home = tempfile::tempdir().unwrap();
        keep_only(&home.path().join(CARGO_FOLDERS), &BTreeSet::new()).unwrap();
    }

    #[test]
    fn cargos_settings_and_programs_are_not_in_the_writes() {
        let folder = Path::new("/Users/example/.tako/cargo/local/abc");
        for name in ["config.toml", "credentials.toml", "bin", ""] {
            let path = folder.join(name);
            let is_writable = writes(folder)
                .iter()
                .any(|rule| path.starts_with(rule.path()));
            assert!(!is_writable, "{name}");
        }
    }
}
