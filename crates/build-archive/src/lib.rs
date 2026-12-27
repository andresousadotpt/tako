use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

pub struct Archive {
    pub folder_url: &'static str,
    pub file: &'static str,
    pub sha256: &'static str,
    pub local_folder_variable: &'static str,
}

impl Archive {
    pub fn fetch(&self, out: &Path) -> PathBuf {
        println!("cargo:rerun-if-env-changed={}", self.local_folder_variable);
        let archive = match env::var_os(self.local_folder_variable) {
            Some(folder) => Path::new(&folder).join(self.file),
            None => self.download(out),
        };
        let bytes = fs::read(&archive)
            .unwrap_or_else(|error| panic!("can't read {}: {error}", archive.display()));
        if let Err(problem) = self.check(&bytes) {
            panic!("{}: {problem}", archive.display());
        }
        archive
    }

    pub fn check(&self, bytes: &[u8]) -> Result<(), String> {
        let expected = self.sha256;
        let found: String = Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if found == expected {
            Ok(())
        } else {
            Err(format!("wrong sha256. Expected {expected}, found {found}."))
        }
    }

    fn download(&self, out: &Path) -> PathBuf {
        let archive = out.join(self.file);
        run(Command::new("/usr/bin/curl")
            .args(["--fail", "--silent", "--show-error", "--location"])
            .args(["--proto", "=https", "--proto-redir", "=https"])
            .args(["--retry", "3"])
            .arg("--output")
            .arg(&archive)
            .arg(format!("{}/{}", self.folder_url, self.file)));
        archive
    }
}

pub fn cargo_variable(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("cargo didn't set {name}"))
}

pub fn run(command: &mut Command) {
    let status = command
        .status()
        .unwrap_or_else(|error| panic!("can't run {command:?}: {error}"));
    assert!(status.success(), "{command:?} stopped with {status}");
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn a_changed_archive_is_refused_with_both_sums() {
        let archive = Archive {
            folder_url: "https://example.com",
            file: "engine.tgz",
            sha256: EMPTY_SHA256,
            local_folder_variable: "TAKO_EXAMPLE_FOLDER",
        };
        assert_eq!(archive.check(b""), Ok(()));
        let refusal = archive.check(b"not the engine").unwrap_err();
        assert!(refusal.contains(EMPTY_SHA256), "{refusal}");
    }
}
