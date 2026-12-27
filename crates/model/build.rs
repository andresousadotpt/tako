use std::path::{Path, PathBuf};
use std::process::Command;

use tako_build_archive::{Archive, cargo_variable, run};

const ONNX_RUNTIME: Archive = Archive {
    folder_url: "https://github.com/microsoft/onnxruntime/releases/download/v1.31.1",
    file: "onnxruntime-osx-arm64-1.31.1.tgz",
    sha256: "2e1344a1926ee50eb25b38153cb6992c3567515aef0e677a1a520a1798896d6f",
    local_folder_variable: "TAKO_ONNX_RUNTIME_FOLDER",
};
const LIBRARY_FOLDER: &str = "onnxruntime-osx-arm64-1.31.1/lib";
const LIBRARY: &str = "libonnxruntime.1.31.1.dylib";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(cargo_variable("OUT_DIR"));
    let engine = out.join(LIBRARY);
    println!("cargo:rustc-env=TAKO_BUILT_ENGINE={}", engine.display());
    if cargo_variable("CARGO_CFG_TARGET_OS") == "macos" {
        let archive = ONNX_RUNTIME.fetch(&out);
        unpack(&archive, &out);
    }
}

fn unpack(archive: &Path, out: &Path) {
    run(Command::new("/usr/bin/tar")
        .args(["--extract", "--gzip", "--strip-components", "2", "--file"])
        .arg(archive)
        .arg("--directory")
        .arg(out)
        .arg(format!("{LIBRARY_FOLDER}/{LIBRARY}")));
}
