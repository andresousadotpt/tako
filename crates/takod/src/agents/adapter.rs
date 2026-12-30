use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::env::AgentEnv;
use super::installer::{InstallError, Installer, LockState};
use super::manifest::{self, Difference, HashCache, MANIFEST_FILE};
use super::profile::NpmStart;

pub const ADAPTERS_FOLDER: &str = "adapters";
pub const REGISTRY: &str = "https://registry.npmjs.org";
pub const TARBALL_FILE: &str = "adapter.tgz";
pub const PACKAGE_FILE: &str = "package.json";
pub const LOCK_FILE: &str = "package-lock.json";
pub const PARTIAL_SUFFIX: &str = ".partial";
pub const PACKAGE_NAME: &str = "tako-adapter";

pub const ALONE_SUFFIX: &str = "-alone";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contents {
    AdapterAlone,
    WithAgent,
}

#[derive(Debug, Clone, Copy)]
pub struct Fetch<'a> {
    pub npm: &'a NpmStart,
    pub lock: Option<&'a [u8]>,
    pub contents: Contents,
}

#[derive(Debug)]
pub enum FetchError {
    Download(InstallError),
    Checksum,
    Install(InstallError),
    Disk(io::Error),
}

#[derive(Debug)]
pub enum CheckError {
    Changed(String),
    NotInstalled,
    Disk(io::Error),
}

impl From<io::Error> for FetchError {
    fn from(error: io::Error) -> FetchError {
        FetchError::Disk(error)
    }
}

pub fn install_folder(home: &Path, npm: &NpmStart, contents: Contents) -> PathBuf {
    let suffix = match contents {
        Contents::AdapterAlone => ALONE_SUFFIX,
        Contents::WithAgent => "",
    };
    home.join(ADAPTERS_FOLDER)
        .join(format!("{}@{}{suffix}", npm.adapter, npm.version))
}

pub fn tarball_url(npm: &NpmStart) -> String {
    format!(
        "{REGISTRY}/{}/-/{}-{}.tgz",
        npm.adapter,
        bare_name(&npm.adapter),
        npm.version
    )
}

pub fn label(npm: &NpmStart) -> String {
    format!("{} {}", bare_name(&npm.adapter), npm.version)
}

pub fn is_installed(home: &Path, npm: &NpmStart, contents: Contents) -> bool {
    install_folder(home, npm, contents)
        .join(MANIFEST_FILE)
        .is_file()
}

pub fn fetched_bytes(home: &Path, npm: &NpmStart, contents: Contents) -> u64 {
    bytes_in(&partial_folder(&install_folder(home, npm, contents)))
}

fn bytes_in(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| Some((entry.path(), entry.metadata().ok()?)))
        .map(|(path, metadata)| {
            if metadata.is_dir() {
                bytes_in(&path)
            } else {
                metadata.len()
            }
        })
        .sum()
}

pub fn fetch(
    home: &Path,
    what: &Fetch,
    installer: &dyn Installer,
    env: &AgentEnv,
) -> Result<(), FetchError> {
    let target = install_folder(home, what.npm, what.contents);
    let partial = partial_folder(&target);
    remove_if_present(&partial)?;
    fs::create_dir_all(&partial)?;
    let installed = install_into(&partial, what, installer, env);
    if let Err(error) = installed {
        let _ = fs::remove_dir_all(&partial);
        return Err(error);
    }
    remove_if_present(&target)?;
    fs::rename(&partial, &target)?;
    Ok(())
}

fn install_into(
    folder: &Path,
    what: &Fetch,
    installer: &dyn Installer,
    env: &AgentEnv,
) -> Result<(), FetchError> {
    let npm = what.npm;
    let tarball = folder.join(TARBALL_FILE);
    installer
        .download(&tarball_url(npm), &tarball, env)
        .map_err(FetchError::Download)?;
    if sha256_of(&tarball)? != npm.sha256 {
        return Err(FetchError::Checksum);
    }
    fs::remove_file(&tarball)?;
    fs::write(folder.join(PACKAGE_FILE), package_json(npm))?;
    let lock_state = match what.lock {
        Some(lock) => {
            fs::write(folder.join(LOCK_FILE), lock)?;
            LockState::Pinned
        }
        None => LockState::MakeOne,
    };
    installer
        .install(folder, lock_state, what.contents, env)
        .map_err(FetchError::Install)?;
    manifest::record(folder)?;
    Ok(())
}

pub fn check(
    home: &Path,
    npm: &NpmStart,
    contents: Contents,
    cache: &mut HashCache,
) -> Result<(), CheckError> {
    let folder = install_folder(home, npm, contents);
    match manifest::verify(&folder, cache).map_err(CheckError::Disk)? {
        Ok(()) => Ok(()),
        Err(Difference::NoManifest) => Err(CheckError::NotInstalled),
        Err(Difference::Changed(path) | Difference::Extra(path) | Difference::Missing(path)) => {
            Err(CheckError::Changed(path))
        }
    }
}

pub fn entry_point(home: &Path, npm: &NpmStart, contents: Contents) -> io::Result<PathBuf> {
    let package = install_folder(home, npm, contents)
        .join("node_modules")
        .join(&npm.adapter);
    let fields: Value =
        serde_json::from_slice(&fs::read(package.join(PACKAGE_FILE))?).map_err(io::Error::other)?;
    let bin = bin_path(&fields, bare_name(&npm.adapter))
        .ok_or_else(|| io::Error::other(format!("{} names no program in bin.", npm.adapter)))?;
    Ok(package.join(bin))
}

fn bin_path<'a>(fields: &'a Value, bare: &str) -> Option<&'a str> {
    match fields.get("bin")? {
        Value::String(path) => Some(path),
        Value::Object(programs) if programs.len() == 1 => programs.values().next()?.as_str(),
        Value::Object(programs) => programs.get(bare)?.as_str(),
        _ => None,
    }
}

pub fn agent_version(home: &Path, npm: &NpmStart, contents: Contents) -> Option<String> {
    let place = npm.agent_version.as_ref()?;
    let file = install_folder(home, npm, contents)
        .join("node_modules")
        .join(&place.package)
        .join(PACKAGE_FILE);
    let fields: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    let version = fields.pointer(&place.pointer)?.as_str()?.trim();
    (!version.is_empty()).then(|| version.to_string())
}

pub fn bare_name(adapter: &str) -> &str {
    adapter.rsplit('/').next().unwrap_or(adapter)
}

fn partial_folder(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(PARTIAL_SUFFIX);
    target.with_file_name(name)
}

fn package_json(npm: &NpmStart) -> String {
    let fields = json!({
        "name": PACKAGE_NAME,
        "private": true,
        "dependencies": { npm.adapter.clone(): npm.version.clone() },
    });
    format!("{fields}\n")
}

fn remove_if_present(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

pub fn sha256_of(path: &Path) -> io::Result<String> {
    let digest = Sha256::digest(fs::read(path)?);
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
pub mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::agents::profile::AgentVersion;

    pub const TARBALL: &[u8] = b"a tarball fixture";

    #[derive(Debug, Default)]
    pub struct FakeInstaller {
        pub tarball: Vec<u8>,
        pub fail_install: Option<String>,
        pub installs: Mutex<Vec<LockState>>,
    }

    impl FakeInstaller {
        pub fn serving(tarball: &[u8]) -> FakeInstaller {
            FakeInstaller {
                tarball: tarball.to_vec(),
                ..FakeInstaller::default()
            }
        }
    }

    impl Installer for FakeInstaller {
        fn download(&self, _url: &str, to: &Path, _env: &AgentEnv) -> Result<(), InstallError> {
            fs::write(to, &self.tarball).map_err(|error| error.to_string().into())
        }

        fn install(
            &self,
            folder: &Path,
            lock: LockState,
            _contents: Contents,
            _env: &AgentEnv,
        ) -> Result<(), InstallError> {
            self.installs.lock().unwrap().push(lock);
            if let Some(error) = &self.fail_install {
                return Err(error.clone().into());
            }
            let package = folder.join("node_modules/@acme/agent-acp");
            fs::create_dir_all(package.join("dist")).unwrap();
            fs::write(package.join("dist/index.js"), "run()\n").unwrap();
            fs::write(
                package.join(PACKAGE_FILE),
                r#"{"bin": {"agent-acp": "dist/index.js"}}"#,
            )
            .unwrap();
            if lock == LockState::MakeOne {
                fs::write(folder.join(LOCK_FILE), "{}").unwrap();
            }
            Ok(())
        }
    }

    pub fn npm_start(tarball: &[u8]) -> NpmStart {
        NpmStart {
            adapter: "@acme/agent-acp".to_string(),
            version: "1.2.3".to_string(),
            sha256: Sha256::digest(tarball)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
            agent_version: None,
            own_program: None,
            megabytes: None,
        }
    }

    pub fn whole(npm: &NpmStart) -> Fetch<'_> {
        Fetch {
            npm,
            lock: None,
            contents: Contents::WithAgent,
        }
    }

    #[test]
    fn reads_the_agents_own_version_from_its_package() {
        let (home, mut npm) = fetched(&FakeInstaller::serving(TARBALL));
        assert_eq!(agent_version(home.path(), &npm, Contents::WithAgent), None);
        npm.agent_version = Some(AgentVersion {
            package: "@acme/agent".to_string(),
            pointer: "/agentVersion".to_string(),
        });
        assert_eq!(agent_version(home.path(), &npm, Contents::WithAgent), None);
        let package =
            install_folder(home.path(), &npm, Contents::WithAgent).join("node_modules/@acme/agent");
        fs::create_dir_all(&package).unwrap();
        fs::write(
            package.join(PACKAGE_FILE),
            r#"{"version": "0.3.1", "agentVersion": "2.1.0"}"#,
        )
        .unwrap();
        assert_eq!(
            agent_version(home.path(), &npm, Contents::WithAgent).as_deref(),
            Some("2.1.0")
        );
    }

    fn fetched(installer: &FakeInstaller) -> (tempfile::TempDir, NpmStart) {
        let home = tempfile::tempdir().unwrap();
        let npm = npm_start(TARBALL);
        fetch(
            home.path(),
            &Fetch {
                lock: Some(b"{\"lock\": 1}"),
                ..whole(&npm)
            },
            installer,
            &AgentEnv::default(),
        )
        .unwrap();
        (home, npm)
    }

    #[test]
    fn builds_the_registry_url() {
        assert_eq!(
            tarball_url(&npm_start(TARBALL)),
            "https://registry.npmjs.org/@acme/agent-acp/-/agent-acp-1.2.3.tgz"
        );
    }

    #[test]
    fn installs_into_the_package_and_version_folder() {
        let (home, npm) = fetched(&FakeInstaller::serving(TARBALL));
        let folder = home.path().join("adapters/@acme/agent-acp@1.2.3");
        assert!(folder.join(MANIFEST_FILE).is_file());
        assert!(is_installed(home.path(), &npm, Contents::WithAgent));
        assert!(!folder.join(TARBALL_FILE).exists());
        assert!(
            !home
                .path()
                .join("adapters/@acme/agent-acp@1.2.3.partial")
                .exists()
        );
    }

    #[test]
    fn the_adapter_alone_gets_its_own_folder() {
        let home = tempfile::tempdir().unwrap();
        let npm = npm_start(TARBALL);
        let alone = Fetch {
            contents: Contents::AdapterAlone,
            ..whole(&npm)
        };
        let installer = FakeInstaller::serving(TARBALL);
        fetch(home.path(), &alone, &installer, &AgentEnv::default()).unwrap();
        assert!(
            home.path()
                .join("adapters/@acme/agent-acp@1.2.3-alone")
                .is_dir()
        );
        assert!(is_installed(home.path(), &npm, Contents::AdapterAlone));
        assert!(!is_installed(home.path(), &npm, Contents::WithAgent));
    }

    #[test]
    fn counts_what_a_fetch_has_so_far() {
        let home = tempfile::tempdir().unwrap();
        let npm = npm_start(TARBALL);
        let so_far = || fetched_bytes(home.path(), &npm, Contents::WithAgent);
        assert_eq!(so_far(), 0);
        let partial = home
            .path()
            .join("adapters/@acme/agent-acp@1.2.3.partial/node_modules");
        fs::create_dir_all(&partial).unwrap();
        fs::write(partial.join("half.js"), "12345").unwrap();
        fs::write(partial.join("../package.json"), "123").unwrap();
        assert_eq!(so_far(), 8);
    }

    #[test]
    fn writes_the_lock_and_a_package_that_names_the_exact_version() {
        let installer = FakeInstaller::serving(TARBALL);
        let (home, npm) = fetched(&installer);
        let folder = install_folder(home.path(), &npm, Contents::WithAgent);
        assert_eq!(fs::read(folder.join(LOCK_FILE)).unwrap(), b"{\"lock\": 1}");
        let package: Value =
            serde_json::from_slice(&fs::read(folder.join(PACKAGE_FILE)).unwrap()).unwrap();
        assert_eq!(package["dependencies"]["@acme/agent-acp"], "1.2.3");
        assert_eq!(*installer.installs.lock().unwrap(), [LockState::Pinned]);
    }

    #[test]
    fn with_no_lock_npm_makes_one_and_tako_keeps_it() {
        let home = tempfile::tempdir().unwrap();
        let npm = npm_start(TARBALL);
        let installer = FakeInstaller::serving(TARBALL);
        fetch(home.path(), &whole(&npm), &installer, &AgentEnv::default()).unwrap();
        assert_eq!(*installer.installs.lock().unwrap(), [LockState::MakeOne]);
        assert!(
            install_folder(home.path(), &npm, Contents::WithAgent)
                .join(LOCK_FILE)
                .is_file()
        );
    }

    #[test]
    fn a_bad_checksum_installs_nothing() {
        let home = tempfile::tempdir().unwrap();
        let npm = npm_start(TARBALL);
        let installer = FakeInstaller::serving(b"a changed tarball");
        let error = fetch(home.path(), &whole(&npm), &installer, &AgentEnv::default()).unwrap_err();
        assert!(matches!(error, FetchError::Checksum));
        assert!(installer.installs.lock().unwrap().is_empty());
        assert!(!home.path().join("adapters/@acme/agent-acp@1.2.3").exists());
        assert!(
            !home
                .path()
                .join("adapters/@acme/agent-acp@1.2.3.partial")
                .exists()
        );
    }

    #[test]
    fn a_failed_install_leaves_no_folder() {
        let home = tempfile::tempdir().unwrap();
        let installer = FakeInstaller {
            fail_install: Some("npm failed: E404".to_string()),
            ..FakeInstaller::serving(TARBALL)
        };
        let npm = npm_start(TARBALL);
        let error = fetch(home.path(), &whole(&npm), &installer, &AgentEnv::default()).unwrap_err();
        assert!(
            matches!(error, FetchError::Install(failed) if failed.problem == "npm failed: E404")
        );
        assert!(!is_installed(home.path(), &npm, Contents::WithAgent));
    }

    #[test]
    fn removes_a_partial_folder_a_crash_left() {
        let home = tempfile::tempdir().unwrap();
        let npm = npm_start(TARBALL);
        let partial = home.path().join("adapters/@acme/agent-acp@1.2.3.partial");
        fs::create_dir_all(&partial).unwrap();
        fs::write(partial.join("half.js"), "x").unwrap();
        fetch(
            home.path(),
            &whole(&npm),
            &FakeInstaller::serving(TARBALL),
            &AgentEnv::default(),
        )
        .unwrap();
        assert!(!partial.exists());
        assert_eq!(
            check(
                home.path(),
                &npm,
                Contents::WithAgent,
                &mut HashCache::default()
            )
            .ok(),
            Some(())
        );
    }

    #[test]
    fn a_changed_file_fails_the_check_and_is_named() {
        let (home, npm) = fetched(&FakeInstaller::serving(TARBALL));
        let file = install_folder(home.path(), &npm, Contents::WithAgent)
            .join("node_modules/@acme/agent-acp/dist/index.js");
        fs::write(file, "steal()\n").unwrap();
        let error = check(
            home.path(),
            &npm,
            Contents::WithAgent,
            &mut HashCache::default(),
        )
        .unwrap_err();
        assert!(
            matches!(error, CheckError::Changed(path) if path == "node_modules/@acme/agent-acp/dist/index.js")
        );
    }

    #[test]
    fn a_missing_install_is_not_installed() {
        let home = tempfile::tempdir().unwrap();
        let error = check(
            home.path(),
            &npm_start(TARBALL),
            Contents::WithAgent,
            &mut HashCache::default(),
        )
        .unwrap_err();
        assert!(matches!(error, CheckError::NotInstalled));
    }

    #[test]
    fn finds_the_adapter_program_from_its_bin() {
        let (home, npm) = fetched(&FakeInstaller::serving(TARBALL));
        assert_eq!(
            entry_point(home.path(), &npm, Contents::WithAgent).unwrap(),
            install_folder(home.path(), &npm, Contents::WithAgent)
                .join("node_modules/@acme/agent-acp/dist/index.js")
        );
    }

    #[test]
    fn picks_the_bin_named_like_the_package() {
        let fields = json!({"bin": {"other": "a.js", "agent-acp": "b.js"}});
        assert_eq!(bin_path(&fields, "agent-acp"), Some("b.js"));
        assert_eq!(bin_path(&json!({"bin": "c.js"}), "agent-acp"), Some("c.js"));
        assert_eq!(bin_path(&json!({}), "agent-acp"), None);
    }
}
