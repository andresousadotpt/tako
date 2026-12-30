use std::fs;
use std::path::Path;

use serde_json::Value;

use super::adapter::{
    self, Contents, FetchError, LOCK_FILE, PACKAGE_FILE, REGISTRY, in_a_partial_folder,
};
use super::installer::{Installer, Job, LockState};
use super::manifest;

const STRONG_CHECKSUM: &str = "sha512-";

pub fn get(
    target: &Path,
    package: &str,
    version: &str,
    installer: &dyn Installer,
    job: &Job,
) -> Result<(), FetchError> {
    in_a_partial_folder(target, |partial| {
        fs::write(
            partial.join(PACKAGE_FILE),
            adapter::package_json(package, version),
        )?;
        installer
            .make_lock(partial, job)
            .map_err(FetchError::Install)?;
        let lock = fs::read_to_string(partial.join(LOCK_FILE))?;
        check_lock(&lock, package, version).map_err(FetchError::NoChecksum)?;
        installer
            .install(partial, LockState::Pinned, Contents::WithAgent, job)
            .map_err(FetchError::Install)?;
        manifest::record(partial)?;
        Ok(())
    })
}

fn check_lock(lock: &str, package: &str, version: &str) -> Result<(), String> {
    let lock: Value = serde_json::from_str(lock)
        .map_err(|error| format!("Can't read npm's lockfile: {error}"))?;
    let packages = lock["packages"]
        .as_object()
        .ok_or("npm's lockfile lists no packages.")?;
    let itself = packages.get(&format!("node_modules/{package}"));
    if itself.and_then(|found| found["version"].as_str()) != Some(version) {
        return Err(format!("npm didn't pick {package} {version}."));
    }
    let unchecked = packages
        .iter()
        .find(|(place, listed)| !place.is_empty() && !has_a_checksum(listed));
    match unchecked {
        Some((place, _)) => Err(format!("npm has no checksum for {place}.")),
        None => Ok(()),
    }
}

fn has_a_checksum(listed: &Value) -> bool {
    if listed["inBundle"] == Value::Bool(true) {
        return true;
    }
    let from_npm = listed["resolved"]
        .as_str()
        .and_then(|from| from.strip_prefix(REGISTRY))
        .is_some_and(|rest| rest.starts_with('/'));
    let is_strong = listed["integrity"]
        .as_str()
        .is_some_and(|integrity| integrity.contains(STRONG_CHECKSUM));
    from_npm && is_strong
}

#[cfg(test)]
pub mod tests {
    use serde_json::json;

    use super::*;
    use crate::agents::adapter::tests::FakeInstaller;

    fn dependency(resolved: &str, integrity: &str) -> Value {
        json!({"version": "2.0.0", "resolved": resolved, "integrity": integrity})
    }

    fn lock_with(dependency: Value) -> String {
        json!({
            "lockfileVersion": 3,
            "packages": {
                "": {"dependencies": {"@acme/agent-acp": "1.2.3"}},
                "node_modules/@acme/agent-acp": {
                    "version": "1.2.3",
                    "resolved": "https://registry.npmjs.org/@acme/agent-acp/-/agent-acp-1.2.3.tgz",
                    "integrity": "sha512-abc",
                },
                "node_modules/dep": dependency,
            },
        })
        .to_string()
    }

    fn checked(dependency: Value) -> Result<(), String> {
        check_lock(&lock_with(dependency), "@acme/agent-acp", "1.2.3")
    }

    const FROM_NPM: &str = "https://registry.npmjs.org/dep/-/dep-2.0.0.tgz";

    #[test]
    fn every_package_needs_npms_strong_checksum() {
        let no_checksum = Err("npm has no checksum for node_modules/dep.".to_string());
        assert_eq!(checked(dependency(FROM_NPM, "sha512-def")), Ok(()));
        assert_eq!(checked(dependency(FROM_NPM, "sha1-def")), no_checksum);
        assert_eq!(checked(json!({"version": "2.0.0"})), no_checksum);
        assert_eq!(
            checked(json!({"version": "2.0.0", "inBundle": true})),
            Ok(())
        );
        for elsewhere in [
            "git+ssh://git@example.com/dep.git#abc",
            "https://example.com/dep.tgz",
            "https://registry.npmjs.org.example.com/dep.tgz",
        ] {
            assert_eq!(checked(dependency(elsewhere, "sha512-def")), no_checksum);
        }
    }

    #[test]
    fn npm_must_pick_the_version_the_registry_pins() {
        let lock = lock_with(dependency(FROM_NPM, "sha512-def"));
        assert_eq!(
            check_lock(&lock, "@acme/agent-acp", "1.2.4"),
            Err("npm didn't pick @acme/agent-acp 1.2.4.".to_string())
        );
    }

    #[test]
    fn nothing_installs_when_a_checksum_is_missing() {
        let home = tempfile::tempdir().unwrap();
        let target = home.path().join("acme@1.2.3");
        let get_with = |lock: String| {
            let installer = FakeInstaller {
                made_lock: lock,
                ..FakeInstaller::default()
            };
            let result = get(
                &target,
                "@acme/agent-acp",
                "1.2.3",
                &installer,
                &Job::default(),
            );
            (result, installer.installs.into_inner().unwrap())
        };
        let (result, installs) = get_with(lock_with(dependency(FROM_NPM, "sha1-def")));
        assert!(matches!(result, Err(FetchError::NoChecksum(_))));
        assert!(installs.is_empty());
        assert!(!target.exists());
        let (result, installs) = get_with(lock_with(dependency(FROM_NPM, "sha512-def")));
        result.unwrap();
        assert_eq!(installs, [LockState::Pinned]);
        assert!(target.join(manifest::MANIFEST_FILE).is_file());
    }
}
