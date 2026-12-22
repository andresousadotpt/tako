use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use tako_platform::system_protection::{SystemIntegrityProtection, SystemProtection};
use tako_protocol::code;
use takod::app_check::AppRule;

use crate::TestTakod;

pub const HARDENED: &str = "runtime";
pub const NOT_HARDENED: &str = "0x0";
pub const TAKES_DYLD_VARIABLES: &str = "com.apple.security.cs.allow-dyld-environment-variables";
pub const LOADS_ANY_LIBRARY: &str = "com.apple.security.cs.disable-library-validation";
pub const WAYS_IN: [&str; 3] = [
    "com.apple.security.get-task-allow",
    TAKES_DYLD_VARIABLES,
    LOADS_ANY_LIBRARY,
];

const LIBRARY: &str = r#"
#include <fcntl.h>
#include <stdlib.h>
__attribute__((constructor)) static void leave_a_mark(void) {
    const char *mark = getenv("TEST_MARK");
    if (mark) open(mark, O_CREAT | O_WRONLY, 0600);
}
"#;

pub struct SignedApps {
    folder: tempfile::TempDir,
    app: PathBuf,
    fake_app: PathBuf,
    takod: TestTakod,
    takod_with_real_protection: TestTakod,
}

impl SignedApps {
    pub fn new(fake_app: &str, rule: AppRule) -> SignedApps {
        let folder = tempfile::tempdir().expect("can't make a temp folder");
        let app = folder.path().join("signed-app");
        SignedApps::start(folder, app, fake_app, rule)
    }

    #[cfg(debug_assertions)]
    pub fn in_the_place_of(app: &Path, fake_app: &str) -> SignedApps {
        let folder = tempfile::tempdir().expect("can't make a temp folder");
        let rule = AppRule::Development(app.to_path_buf());
        SignedApps::start(folder, app.to_path_buf(), fake_app, rule)
    }

    fn start(folder: tempfile::TempDir, app: PathBuf, fake_app: &str, rule: AppRule) -> SignedApps {
        SignedApps {
            folder,
            app,
            fake_app: PathBuf::from(fake_app),
            takod: TestTakod::start_with(|config| config.app_rule = rule.clone()),
            takod_with_real_protection: TestTakod::start_with(|config| {
                config.app_rule = rule;
                config.system_protection = Arc::new(SystemIntegrityProtection);
            }),
        }
    }

    pub fn unsigned(&self) -> PathBuf {
        copy(&self.fake_app, &self.app);
        self.app.clone()
    }

    pub fn signed(&self, identifier: &str, options: &str, entitlements: &[&str]) -> PathBuf {
        let app = self.unsigned();
        let list = self.folder.path().join("entitlements.plist");
        fs::write(&list, property_list(entitlements)).expect("can't write the entitlements");
        run(Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-", "--identifier", identifier])
            .args(["--options", options, "--entitlements"])
            .args([&list, &app]));
        app
    }

    pub fn is_admitted(&self, app: &Path) -> bool {
        is_admitted(app, &self.takod.socket_path())
    }

    pub fn refusal(&self, app: &Path) -> String {
        refusal(app, &self.takod.socket_path())
    }

    pub fn start_with_a_library(&self, app: &Path) -> WithLibrary {
        let mark = self.folder.path().join("mark");
        let _ = fs::remove_file(&mark);
        let is_admitted = says_it_is_admitted(
            fake_app("use", app, &self.takod_with_real_protection.socket_path())
                .env("DYLD_INSERT_LIBRARIES", self.library())
                .env("TEST_MARK", &mark),
        );
        WithLibrary {
            library_loaded: mark.exists(),
            is_admitted,
        }
    }

    fn library(&self) -> PathBuf {
        let source = self.folder.path().join("library.c");
        let library = self.folder.path().join("library.dylib");
        fs::write(&source, LIBRARY).expect("can't write the library");
        run(Command::new("/usr/bin/cc")
            .args(["-dynamiclib", "-o"])
            .args([&library, &source]));
        library
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WithLibrary {
    pub library_loaded: bool,
    pub is_admitted: bool,
}

impl WithLibrary {
    pub fn in_an_app_with_no_way_in() -> WithLibrary {
        let is_kept_out = system_protection_is_on();
        WithLibrary {
            library_loaded: !is_kept_out,
            is_admitted: is_kept_out,
        }
    }
}

pub fn system_protection_is_on() -> bool {
    SystemIntegrityProtection
        .is_on()
        .expect("macOS doesn't say if System Integrity Protection is on")
}

pub fn is_admitted(app: &Path, socket: &Path) -> bool {
    says_it_is_admitted(&mut fake_app("use", app, socket))
}

pub fn refusal(app: &Path, socket: &Path) -> String {
    run(&mut fake_app("ask", app, socket))
}

pub fn copy(program: &Path, to: &Path) {
    let _ = fs::remove_file(to);
    fs::copy(program, to).expect("can't copy the program");
}

fn fake_app(mode: &str, app: &Path, socket: &Path) -> Command {
    let mut command = Command::new(app);
    command.arg(mode).arg(socket);
    command
}

fn says_it_is_admitted(command: &mut Command) -> bool {
    let answer = run(command);
    let first = answer.lines().next().expect("the app said nothing");
    if first == code::INVALID_PARAMS.to_string() {
        return true;
    }
    assert_eq!(first, code::ONLY_THE_APP.to_string());
    false
}

pub(crate) fn run(command: &mut Command) -> String {
    let output = command.output().expect("can't start the program");
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).expect("the output isn't text")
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
