#![cfg(target_os = "macos")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tako_integration::TestTakod;
use tako_protocol::code;
use takod::app_check::AppRule;

const FAKE_APP: &str = env!("CARGO_BIN_EXE_fake-app");
const IDENTIFIER: &str = "com.example.fake-app";
const HARDENED: &str = "runtime";
const NOT_HARDENED: &str = "0x0";
const DEBUGGER_MAY_ATTACH: &str = "com.apple.security.get-task-allow";
const TAKES_DYLD_VARIABLES: &str = "com.apple.security.cs.allow-dyld-environment-variables";
const LOADS_ANY_LIBRARY: &str = "com.apple.security.cs.disable-library-validation";
const USES_THE_MICROPHONE: &str = "com.apple.security.device.audio-input";
const LIBRARY: &str = r#"
#include <fcntl.h>
#include <stdlib.h>
__attribute__((constructor)) static void leave_a_mark(void) {
    const char *mark = getenv("TEST_MARK");
    if (mark) open(mark, O_CREAT | O_WRONLY, 0600);
}
"#;

struct SignedApps {
    folder: tempfile::TempDir,
    takod: TestTakod,
}

impl SignedApps {
    fn new() -> SignedApps {
        SignedApps {
            folder: tempfile::tempdir().unwrap(),
            takod: TestTakod::start_with(|config| {
                config.app_rule = AppRule::Signed {
                    requirement: format!(r#"identifier "{IDENTIFIER}""#),
                }
            }),
        }
    }

    fn sign(&self, identifier: &str, options: &str, entitlements: &[&str]) -> PathBuf {
        let app = self.folder.path().join("fake-app");
        let _ = fs::remove_file(&app);
        fs::copy(FAKE_APP, &app).unwrap();
        let list = self.folder.path().join("entitlements.plist");
        fs::write(&list, property_list(entitlements)).unwrap();
        run(Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-", "--identifier", identifier])
            .args(["--options", options, "--entitlements"])
            .args([&list, &app]));
        app
    }

    fn library(&self) -> PathBuf {
        let source = self.folder.path().join("library.c");
        let library = self.folder.path().join("library.dylib");
        fs::write(&source, LIBRARY).unwrap();
        run(Command::new("/usr/bin/cc")
            .args(["-dynamiclib", "-o"])
            .args([&library, &source]));
        library
    }

    fn mark(&self) -> PathBuf {
        self.folder.path().join("mark")
    }

    fn command(&self, app: &Path) -> Command {
        let mut command = Command::new(app);
        command.arg("use").arg(self.takod.socket_path());
        command
    }

    fn is_admitted(&self, command: &mut Command) -> bool {
        let answer = run(command);
        let first = answer.lines().next().unwrap().to_string();
        if first == code::INVALID_PARAMS.to_string() {
            return true;
        }
        assert_eq!(first, code::ONLY_THE_APP.to_string());
        false
    }
}

fn run(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn property_list(entitlements: &[&str]) -> String {
    let keys: String = entitlements
        .iter()
        .map(|name| format!("<key>{name}</key><true/>"))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>{keys}</dict></plist>"#
    )
}

#[test]
fn the_app_needs_its_own_signature_and_the_hardened_runtime() {
    let apps = SignedApps::new();
    for (identifier, options, is_right) in [
        (IDENTIFIER, HARDENED, true),
        (IDENTIFIER, NOT_HARDENED, false),
        ("com.example.other", HARDENED, false),
    ] {
        let app = apps.sign(identifier, options, &[USES_THE_MICROPHONE]);
        assert_eq!(
            apps.is_admitted(&mut apps.command(&app)),
            is_right,
            "{identifier}, {options}"
        );
    }
}

#[test]
fn an_app_that_lets_other_code_in_is_refused() {
    let apps = SignedApps::new();
    for entitlement in [DEBUGGER_MAY_ATTACH, TAKES_DYLD_VARIABLES, LOADS_ANY_LIBRARY] {
        let app = apps.sign(IDENTIFIER, HARDENED, &[entitlement]);
        assert!(!apps.is_admitted(&mut apps.command(&app)), "{entitlement}");
    }
}

#[test]
fn a_library_inserted_into_the_app_gets_no_terminal() {
    let apps = SignedApps::new();
    let library = apps.library();
    let open: &[&str] = &[TAKES_DYLD_VARIABLES, LOADS_ANY_LIBRARY];
    for (options, entitlements, loads) in [
        (HARDENED, &[][..], false),
        (HARDENED, open, true),
        (NOT_HARDENED, &[][..], true),
    ] {
        let app = apps.sign(IDENTIFIER, options, entitlements);
        let mut command = apps.command(&app);
        command
            .env("DYLD_INSERT_LIBRARIES", &library)
            .env("TEST_MARK", apps.mark());
        let is_admitted = apps.is_admitted(&mut command);
        assert_eq!(apps.mark().exists(), loads, "{options}, {entitlements:?}");
        assert_eq!(is_admitted, !loads, "{options}, {entitlements:?}");
        let _ = fs::remove_file(apps.mark());
    }
}
