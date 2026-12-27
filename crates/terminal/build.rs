use std::path::{Path, PathBuf};
use std::process::Command;

use tako_build_archive::{Archive, cargo_variable, run};

const GHOSTTY: Archive = Archive {
    folder_url: "https://release.files.ghostty.org/libghostty-vt/1.1.0",
    file: "ghostty-vt-1.1.0.xcframework.zip",
    sha256: "b5f38b438b152a9814ecb17b97b8303e61a56533613034f4486af4395def236a",
    local_folder_variable: "TAKO_GHOSTTY_FOLDER",
};
const LIBRARY: &str = "ghostty-vt.xcframework/macos-arm64_x86_64/libghostty-vt.a";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if cargo_variable("CARGO_CFG_TARGET_OS") != "macos" {
        return;
    }
    let out = PathBuf::from(cargo_variable("OUT_DIR"));
    let archive = GHOSTTY.fetch(&out);
    unpack(&archive, &out);
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ghostty-vt");
}

fn unpack(archive: &Path, out: &Path) {
    run(Command::new("/usr/bin/unzip")
        .args(["-o", "-q", "-j"])
        .arg(archive)
        .arg(LIBRARY)
        .arg("-d")
        .arg(out));
}
