use std::collections::{BTreeSet, HashMap};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::agents::run::run_within;
use crate::git::ignore_inherited_repo;
use crate::trust::digest::bytes_hash;

const CARGO_TOML: &str = "Cargo.toml";
const CARGO_LOCK: &str = "Cargo.lock";
const RETRIES: &str = "1";

type ContentHash = Option<String>;

#[derive(Debug)]
pub struct CargoFetch {
    pub cargo: PathBuf,
    pub path: OsString,
    pub cargo_folder: PathBuf,
    pub projects: Vec<PathBuf>,
    pub repo_settings: Vec<String>,
    pub your_settings: Vec<PathBuf>,
    pub limit: Duration,
    pub fetched: Mutex<HashMap<PathBuf, ContentHash>>,
}

pub fn changes_libraries(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name == CARGO_TOML || name == CARGO_LOCK)
}

fn content_hash(path: &Path) -> ContentHash {
    let is_a_file = fs::metadata(path).is_ok_and(|metadata| metadata.is_file());
    let bytes = is_a_file.then(|| fs::read(path).ok())??;
    Some(bytes_hash(&bytes))
}

impl CargoFetch {
    pub async fn run(self: Arc<Self>) -> bool {
        let projects = self.projects.iter();
        let files = projects
            .flat_map(|project| [project.join(CARGO_TOML), project.join(CARGO_LOCK)])
            .collect();
        self.run_if_changed(files).await
    }

    pub async fn run_if_changed(self: Arc<Self>, files: BTreeSet<PathBuf>) -> bool {
        tokio::task::spawn_blocking(move || self.fetch_if_changed(files))
            .await
            .unwrap_or(false)
    }

    fn fetch_if_changed(&self, files: BTreeSet<PathBuf>) -> bool {
        let mut fetched = self.fetched.lock().unwrap_or_else(PoisonError::into_inner);
        let mut has_changed = false;
        for file in files {
            let content = content_hash(&file);
            has_changed |= fetched.get(&file) != Some(&content);
            fetched.insert(file, content);
        }
        has_changed && self.fetch_all()
    }

    fn fetch_all(&self) -> bool {
        let failed = self.projects.iter().filter(|project| !self.fetch(project));
        failed.count() == 0
    }

    fn fetch(&self, project: &Path) -> bool {
        if project.join(CARGO_LOCK).is_symlink() {
            tracing::warn!("no fetch of Rust libraries: Cargo.lock is a link");
            return false;
        }
        match run_within(&mut self.command(project), self.limit) {
            Ok(finished) if finished.status.success() => true,
            failed => {
                let how = failed.map(|finished| finished.status);
                tracing::warn!(?how, "can't fetch every Rust library of a repo");
                false
            }
        }
    }

    fn command(&self, project: &Path) -> Command {
        let mut command = Command::new(&self.cargo);
        ignore_inherited_repo(&mut command);
        command.args(["fetch", "--quiet", "--manifest-path"]);
        command.arg(project.join(CARGO_TOML));
        for setting in &self.repo_settings {
            command.args(["--config", setting]);
        }
        for file in &self.your_settings {
            command.arg("--config").arg(file);
        }
        command
            .env("PATH", &self.path)
            .env("CARGO_HOME", &self.cargo_folder)
            .env("CARGO_NET_RETRY", RETRIES)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("SSH_ASKPASS_REQUIRE", "never")
            .current_dir(&self.cargo_folder);
        command
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    struct Setup {
        _folder: tempfile::TempDir,
        fetch: CargoFetch,
        project: PathBuf,
        log: PathBuf,
    }

    fn setup(exit: u8) -> Setup {
        let folder = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(folder.path()).unwrap();
        let log = root.join("log");
        let cargo = root.join("cargo");
        let script = format!(
            "#!/bin/sh\necho \"$(pwd -P) $CARGO_HOME $*\" >> '{}'\nexit {exit}\n",
            log.display()
        );
        fs::write(&cargo, script).unwrap();
        fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
        for name in ["own", "api"] {
            fs::create_dir(root.join(name)).unwrap();
        }
        let project = root.join("api");
        Setup {
            fetch: CargoFetch {
                cargo,
                path: OsString::from("/usr/bin:/bin"),
                cargo_folder: root.join("own"),
                projects: vec![project.clone()],
                repo_settings: vec![
                    "registries.\"acme\".index=\"https://example.com\"".to_string(),
                ],
                your_settings: vec![root.join("config.toml")],
                limit: Duration::from_secs(20),
                fetched: Mutex::default(),
            },
            project,
            log,
            _folder: folder,
        }
    }

    #[test]
    fn fetches_from_its_own_folder_and_your_settings_come_last() {
        let setup = setup(0);
        assert!(setup.fetch.fetch_all());
        let own = setup.fetch.cargo_folder.display();
        let expected = format!(
            "{own} {own} fetch --quiet --manifest-path {}/Cargo.toml --config {} --config {}\n",
            setup.project.display(),
            setup.fetch.repo_settings[0],
            setup.fetch.your_settings[0].display()
        );
        assert_eq!(fs::read_to_string(&setup.log).unwrap(), expected);
    }

    #[test]
    fn a_lock_file_that_is_a_link_stops_the_fetch() {
        let setup = setup(0);
        symlink("/etc/hosts", setup.project.join(CARGO_LOCK)).unwrap();
        assert!(!setup.fetch.fetch_all());
        assert!(!setup.log.exists());
    }

    #[test]
    fn one_project_that_fails_doesnt_stop_the_next_one() {
        let mut setup = setup(1);
        setup.fetch.projects.push(setup.project.clone());
        assert!(!setup.fetch.fetch_all());
        let log = fs::read_to_string(&setup.log).unwrap();
        assert_eq!(log.lines().count(), 2);
    }

    #[test]
    fn fetches_again_only_when_the_content_changes() {
        let setup = setup(0);
        let manifest = setup.project.join(CARGO_TOML);
        let fetch = || {
            setup
                .fetch
                .fetch_if_changed(BTreeSet::from([manifest.clone()]))
        };
        fs::write(&manifest, "a").unwrap();
        assert!(fetch());
        fs::write(&manifest, "a").unwrap();
        assert!(!fetch());
        fs::write(&manifest, "b").unwrap();
        assert!(fetch());
        fs::remove_file(&manifest).unwrap();
        assert!(fetch());
        assert!(!fetch());
    }

    #[test]
    fn only_a_manifest_or_a_lock_file_changes_the_libraries() {
        assert!(changes_libraries(Path::new("/repos/api/Cargo.toml")));
        assert!(changes_libraries(Path::new("/repos/api/Cargo.lock")));
        assert!(!changes_libraries(Path::new("/repos/api/src/main.rs")));
    }
}
