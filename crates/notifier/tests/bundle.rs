use std::path::{Path, PathBuf};
use std::process::Command;

const PROGRAM: &str = env!("CARGO_BIN_EXE_tako-notifier");
const ID: &str = "io.github.andresousadotpt.tako.notifier";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn says(info: &Path, key: &str) -> String {
    let output = Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw"])
        .arg(info)
        .output()
        .unwrap();
    assert!(output.status.success(), "{key}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

#[test]
fn the_app_has_all_that_macos_needs_to_show_it_as_tako() {
    for (built_for, id, name) in [
        ("release", ID.to_string(), "tako"),
        (
            "development",
            format!("{ID}.development"),
            "tako (development)",
        ),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let made = Command::new(repo().join("scripts/notifier-app.sh"))
            .arg(PROGRAM)
            .arg(folder.path())
            .arg(built_for)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let contents = folder.path().join("tako Notifier.app/Contents");
        let info = contents.join("Info.plist");
        assert_eq!(says(&info, "CFBundleIdentifier"), id);
        assert_eq!(says(&info, "CFBundleName"), name);
        assert_eq!(says(&info, "LSUIElement"), "true");
        for key in ["CFBundleShortVersionString", "CFBundleVersion"] {
            assert_eq!(says(&info, key), env!("CARGO_PKG_VERSION"));
        }
        let program = says(&info, "CFBundleExecutable");
        assert!(contents.join("MacOS").join(program).is_file());
        let icon = format!("{}.icns", says(&info, "CFBundleIconFile"));
        assert!(contents.join("Resources").join(icon).is_file());
    }
}

#[test]
fn the_program_says_that_it_needs_its_app() {
    let output = Command::new(PROGRAM).output().unwrap();
    assert!(!output.status.success());
    let says = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(says.contains("tako Notifier.app"), "{says}");
}
