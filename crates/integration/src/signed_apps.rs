use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

const SIGN_APP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/sign-app.sh");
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
    fake_app: PathBuf,
    takod: TestTakod,
}

impl SignedApps {
    pub fn new(fake_app: &str, rule: impl FnOnce(PathBuf) -> AppRule) -> SignedApps {
        let folder = tempfile::tempdir().expect("can't make a temp folder");
        let rule = rule(app_in(folder.path()));
        SignedApps {
            folder,
            fake_app: PathBuf::from(fake_app),
            takod: TestTakod::start_with(|config| config.app_rule = rule),
        }
    }

    pub fn unsigned(&self) -> PathBuf {
        copy(&self.fake_app, self.folder.path())
    }

    pub fn signed_for_development(&self) -> PathBuf {
        copy_signed_for_development(&self.fake_app, self.folder.path())
    }

    pub fn signed_in_another_folder(&self) -> PathBuf {
        let folder = self.folder.path().join("another");
        fs::create_dir_all(&folder).expect("can't make a folder");
        copy_signed_for_development(&self.fake_app, &folder)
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
        is_admitted(&mut self.command("use", app))
    }

    pub fn refusal(&self, app: &Path) -> String {
        run(&mut self.command("ask", app))
    }

    pub fn start_with_a_library(&self, app: &Path) -> WithLibrary {
        let mark = self.folder.path().join("mark");
        let _ = fs::remove_file(&mark);
        let is_admitted = is_admitted(
            self.command("use", app)
                .env("DYLD_INSERT_LIBRARIES", self.library())
                .env("TEST_MARK", &mark),
        );
        WithLibrary {
            library_loaded: mark.exists(),
            is_admitted,
        }
    }

    fn command(&self, mode: &str, app: &Path) -> Command {
        let mut command = Command::new(app);
        command.arg(mode).arg(self.takod.socket_path());
        command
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

#[derive(Debug, PartialEq, Eq)]
pub struct WithLibrary {
    pub library_loaded: bool,
    pub is_admitted: bool,
}

pub fn copy_signed_for_development(program: &Path, folder: &Path) -> PathBuf {
    let app = copy(program, folder);
    run(Command::new(SIGN_APP).arg(&app));
    app
}

fn copy(program: &Path, folder: &Path) -> PathBuf {
    let app = app_in(folder);
    let _ = fs::remove_file(&app);
    fs::copy(program, &app).expect("can't copy the program");
    app
}

fn app_in(folder: &Path) -> PathBuf {
    folder.join("tako-app")
}

fn is_admitted(command: &mut Command) -> bool {
    let answer = run(command);
    let first = answer.lines().next().expect("the app said nothing");
    if first == code::INVALID_PARAMS.to_string() {
        return true;
    }
    assert_eq!(first, code::ONLY_THE_APP.to_string());
    false
}

fn run(command: &mut Command) -> String {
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
