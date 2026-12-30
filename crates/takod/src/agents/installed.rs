use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::acp_registry::{Get, ListedAgent};
use super::adapter::{FetchError, PARTIAL_SUFFIX, remove_if_present};
use super::download::{self, INSTALLED_AGENTS};
use super::installer::{Installer, Job};
use super::manifest::MANIFEST_FILE;
use super::npm_package;
use crate::atomic;
use crate::layout::create_folder;

const RECORD_EXTENSION: &str = "json";

pub fn folder_of(home: &Path, agent: &ListedAgent) -> PathBuf {
    download::folder(home, &agent.name, &agent.version)
}

pub fn is_complete(folder: &Path) -> bool {
    folder.join(MANIFEST_FILE).is_file()
}

pub fn get(
    home: &Path,
    agent: &ListedAgent,
    installer: &dyn Installer,
    job: &Job,
) -> Result<(), FetchError> {
    let target = folder_of(home, agent);
    match &agent.get {
        Get::Archive { download, .. } => download::get(&target, download, installer, job)?,
        Get::Npm {
            package, version, ..
        } => npm_package::get(&target, package, version, installer, job)?,
        Get::Nothing { why } => return Err(FetchError::Unpack(why.clone())),
    }
    remember(home, agent)?;
    Ok(())
}

pub fn read_all(home: &Path) -> Vec<ListedAgent> {
    let entries = fs::read_dir(home.join(INSTALLED_AGENTS));
    let records = entries.into_iter().flatten().flatten();
    records.filter_map(|entry| read(&entry.path())).collect()
}

fn read(path: &Path) -> Option<ListedAgent> {
    let is_a_record = path
        .extension()
        .is_some_and(|extension| extension == RECORD_EXTENSION);
    let agent: ListedAgent = is_a_record
        .then(|| fs::read(path).ok())
        .flatten()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())?;
    let is_its_own = path.file_stem().is_some_and(|stem| stem == &*agent.name);
    (is_its_own && agent.is_safe()).then_some(agent)
}

fn remember(home: &Path, agent: &ListedAgent) -> io::Result<()> {
    let record = serde_json::to_vec(agent).map_err(io::Error::other)?;
    atomic::replace_file(&record_path(home, &agent.name), &record)
}

fn record_path(home: &Path, name: &str) -> PathBuf {
    home.join(INSTALLED_AGENTS)
        .join(format!("{name}.{RECORD_EXTENSION}"))
}

pub fn remove(home: &Path, name: &str) -> io::Result<()> {
    match fs::remove_file(record_path(home, name)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    for folder in folders_of(home, name) {
        remove_if_present(&folder)?;
    }
    Ok(())
}

pub fn has_a_copy(home: &Path, name: &str) -> bool {
    folders_of(home, name)
        .iter()
        .any(|folder| is_complete(folder))
}

pub fn remove_old_copies(home: &Path, name: &str, version: &str) {
    let now = download::folder(home, name, version);
    if !is_complete(&now) {
        return;
    }
    for folder in folders_of(home, name) {
        if folder != now {
            let _ = remove_if_present(&folder);
        }
    }
}

pub fn remove_unfinished(home: &Path) {
    for (_, folder) in folders(home) {
        if is_partial(&folder) {
            let _ = remove_if_present(&folder);
        }
    }
}

pub fn make_folder(home: &Path) {
    if let Err(error) = create_folder(&home.join(INSTALLED_AGENTS)) {
        tracing::warn!(?error, "can't make the folder for installed agents");
    }
}

fn is_partial(folder: &Path) -> bool {
    folder.to_string_lossy().ends_with(PARTIAL_SUFFIX)
}

fn folders_of(home: &Path, name: &str) -> Vec<PathBuf> {
    folders(home)
        .into_iter()
        .filter(|(owner, _)| owner == name)
        .map(|(_, folder)| folder)
        .collect()
}

fn folders(home: &Path) -> Vec<(String, PathBuf)> {
    let entries = fs::read_dir(home.join(INSTALLED_AGENTS));
    entries
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let folder = entry.file_name().to_string_lossy().into_owned();
            let (name, _) = folder.split_once('@')?;
            Some((name.to_string(), entry.path()))
        })
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::agents::acp_registry::RunWith;
    use crate::agents::adapter::sha256_of;
    use crate::agents::adapter::tests::FakeInstaller;
    use crate::agents::download::Download;
    use crate::agents::download::tests::{archive_of, write_program};

    pub fn acme(version: &str) -> (ListedAgent, FakeInstaller) {
        let source = tempfile::tempdir().unwrap();
        write_program(&source.path().join("acme"));
        let archive = archive_of(source.path());
        let bytes = source.path().join("bytes");
        fs::write(&bytes, &archive).unwrap();
        let agent = ListedAgent {
            name: "acme".to_string(),
            shown_name: "Acme".to_string(),
            version: version.to_string(),
            maker: Some("Acme".to_string()),
            license: Some("MIT".to_string()),
            page: None,
            get: Get::Archive {
                download: Download {
                    url: "https://example.com/acme.tar.gz".to_string(),
                    sha256: sha256_of(&bytes).unwrap(),
                    program: PathBuf::from("acme"),
                },
                run: RunWith {
                    args: vec!["acp".to_string()],
                    ..RunWith::default()
                },
            },
        };
        (agent, FakeInstaller::serving(&archive))
    }

    pub fn install(home: &Path, version: &str) -> ListedAgent {
        let (agent, installer) = acme(version);
        get(home, &agent, &installer, &Job::default()).unwrap();
        agent
    }

    #[test]
    fn an_installed_agent_is_there_after_a_restart() {
        let home = tempfile::tempdir().unwrap();
        make_folder(home.path());
        let agent = install(home.path(), "1.0.0");
        assert_eq!(read_all(home.path()), [agent]);
    }

    #[test]
    fn an_update_replaces_the_old_version() {
        let home = tempfile::tempdir().unwrap();
        make_folder(home.path());
        let old = install(home.path(), "1.0.0");
        let new = install(home.path(), "1.1.0");
        assert_eq!(read_all(home.path()), std::slice::from_ref(&new));
        assert!(is_complete(&folder_of(home.path(), &old)));
        remove_old_copies(home.path(), "acme", "1.1.0");
        assert!(!folder_of(home.path(), &old).exists());
        assert!(is_complete(&folder_of(home.path(), &new)));
    }

    #[test]
    fn remove_leaves_nothing_of_it_and_the_rest_alone() {
        let home = tempfile::tempdir().unwrap();
        make_folder(home.path());
        install(home.path(), "1.0.0");
        let other = home.path().join(INSTALLED_AGENTS).join("acme-two@1.0.0");
        fs::create_dir_all(&other).unwrap();
        remove(home.path(), "acme").unwrap();
        assert!(read_all(home.path()).is_empty());
        assert!(!has_a_copy(home.path(), "acme"));
        assert!(other.is_dir());
    }

    #[test]
    fn a_changed_record_that_leaves_the_folder_is_ignored() {
        let home = tempfile::tempdir().unwrap();
        make_folder(home.path());
        let mut agent = install(home.path(), "1.0.0");
        let Get::Archive { download, .. } = &mut agent.get else {
            panic!("not an archive");
        };
        download.program = PathBuf::from("../../../bin/sh");
        remember(home.path(), &agent).unwrap();
        assert!(read_all(home.path()).is_empty());
    }

    #[test]
    fn a_start_clears_what_a_crash_left() {
        let home = tempfile::tempdir().unwrap();
        let partial = home
            .path()
            .join(INSTALLED_AGENTS)
            .join("acme@1.0.0.partial");
        fs::create_dir_all(&partial).unwrap();
        remove_unfinished(home.path());
        assert!(!partial.exists());
    }
}
