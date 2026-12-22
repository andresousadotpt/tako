#![cfg(all(target_os = "macos", debug_assertions))]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tako_integration::development_build::{APP, DevelopmentBuild, names_in};
use tako_integration::signed_apps::{
    HARDENED, LOADS_ANY_LIBRARY, NOT_HARDENED, SignedApps, TAKES_DYLD_VARIABLES, WAYS_IN,
    WithLibrary,
};
use tempfile::TempDir;

const FAKE_APP: &str = env!("CARGO_BIN_EXE_fake-app");
const HOW_TO_FIX: &str = "make run-app";

struct Setup {
    home: TempDir,
    build: DevelopmentBuild,
    apps: SignedApps,
}

impl Setup {
    fn new() -> Setup {
        let home = tempfile::tempdir().unwrap();
        let build = DevelopmentBuild::with_app(home.path(), FAKE_APP);
        let apps = SignedApps::in_the_place_of(&build.copy_app(), FAKE_APP);
        Setup { home, build, apps }
    }

    fn assert_refused_with_a_way_to_fix_it(&self, app: &Path, what: &str) {
        assert!(!self.apps.is_admitted(app), "{what}");
        assert!(self.apps.refusal(app).contains(HOW_TO_FIX), "{what}");
    }
}

#[test]
fn only_a_signed_app_with_no_way_in_can_use_terminals() {
    let setup = Setup::new();
    let app = setup.build.copy_app();
    assert!(setup.apps.is_admitted(&app));
    let app = setup.apps.unsigned();
    setup.assert_refused_with_a_way_to_fix_it(&app, "unsigned");
    let app = setup.apps.signed(APP, NOT_HARDENED, &[]);
    setup.assert_refused_with_a_way_to_fix_it(&app, "not hardened");
    for entitlement in WAYS_IN {
        let app = setup.apps.signed(APP, HARDENED, &[entitlement]);
        setup.assert_refused_with_a_way_to_fix_it(&app, entitlement);
    }
}

#[test]
fn a_library_inserted_into_the_development_app_gets_no_terminal() {
    let setup = Setup::new();
    let refused = WithLibrary {
        library_loaded: true,
        is_admitted: false,
    };
    let kept_out = WithLibrary {
        library_loaded: false,
        is_admitted: true,
    };
    let app = setup.apps.unsigned();
    assert_eq!(setup.apps.start_with_a_library(&app), refused);
    let ways_in = [TAKES_DYLD_VARIABLES, LOADS_ANY_LIBRARY];
    let app = setup.apps.signed(APP, HARDENED, &ways_in);
    assert_eq!(setup.apps.start_with_a_library(&app), refused);
    let app = setup.build.copy_app();
    assert_eq!(setup.apps.start_with_a_library(&app), kept_out);
}

#[test]
fn a_program_in_the_build_folder_in_the_place_of_the_app_is_refused() {
    let setup = Setup::new();
    let copy = setup.build.copy_app();
    let signed = tempfile::tempdir().unwrap();
    let other = setup.build.add(APP, Path::new(FAKE_APP));
    setup.assert_refused_with_a_way_to_fix_it(&other, "unsigned");
    let hardened = SignedApps::in_the_place_of(&signed.path().join(APP), FAKE_APP).signed(
        "com.example.other",
        HARDENED,
        &[],
    );
    let other = setup.build.add(APP, &hardened);
    setup.assert_refused_with_a_way_to_fix_it(&other, "signed ad hoc");
    assert!(setup.apps.is_admitted(&copy));
}

#[test]
fn a_copy_is_private_and_holds_only_the_newest_programs() {
    let setup = Setup::new();
    setup.build.copy_app();
    let copy = setup.build.copy(&[APP]);
    assert_eq!(names_in(&copy), ["build-folder", APP]);
    for folder in [&copy, copy.parent().unwrap()] {
        let mode = fs::metadata(folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{}", folder.display());
    }
}

#[test]
fn each_build_folder_has_its_own_copy_until_it_is_deleted() {
    let setup = Setup::new();
    let first = setup.build.copy(&[APP]);
    let second_build = DevelopmentBuild::with_app(setup.home.path(), FAKE_APP);
    let second = second_build.copy(&[APP]);
    assert_ne!(first, second);
    assert!(first.is_dir());
    drop(second_build);
    setup.build.copy_app();
    assert!(first.is_dir() && !second.exists());
}
