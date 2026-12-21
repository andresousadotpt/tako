use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "build/archive.rs"]
mod archive;

const URL: &str = "https://release.files.ghostty.org/libghostty-vt/1.1.0";
const ARCHIVE: &str = "ghostty-vt-1.1.0.xcframework.zip";
const LIBRARY: &str = "ghostty-vt.xcframework/macos-arm64_x86_64/libghostty-vt.a";
const LOCAL_FOLDER_VARIABLE: &str = "TAKO_GHOSTTY_FOLDER";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build/archive.rs");
    println!("cargo:rerun-if-env-changed={LOCAL_FOLDER_VARIABLE}");
    if variable("CARGO_CFG_TARGET_OS") != "macos" {
        return;
    }
    let out = PathBuf::from(variable("OUT_DIR"));
    let archive = find_archive(&out);
    check_sha256(&archive);
    unpack(&archive, &out);
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ghostty-vt");
}

fn variable(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("cargo didn't set {name}"))
}

fn find_archive(out: &Path) -> PathBuf {
    if let Some(folder) = env::var_os(LOCAL_FOLDER_VARIABLE) {
        return Path::new(&folder).join(ARCHIVE);
    }
    let archive = out.join(ARCHIVE);
    run(Command::new("/usr/bin/curl")
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args([
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--retry",
            "3",
        ])
        .arg("--output")
        .arg(&archive)
        .arg(format!("{URL}/{ARCHIVE}")));
    archive
}

fn check_sha256(archive: &Path) {
    let bytes = fs::read(archive)
        .unwrap_or_else(|error| panic!("can't read {}: {error}", archive.display()));
    if let Err(problem) = archive::check_sha256(&bytes) {
        panic!("{}: {problem}", archive.display());
    }
}

fn unpack(archive: &Path, out: &Path) {
    run(Command::new("/usr/bin/unzip")
        .args(["-o", "-q", "-j"])
        .arg(archive)
        .arg(LIBRARY)
        .arg("-d")
        .arg(out));
}

fn run(command: &mut Command) {
    let status = command
        .status()
        .unwrap_or_else(|error| panic!("can't run {command:?}: {error}"));
    assert!(status.success(), "{command:?} stopped with {status}");
}
