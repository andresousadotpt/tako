#![cfg(all(target_os = "macos", debug_assertions))]

use tako_integration::signed_apps::{
    HARDENED, LOADS_ANY_LIBRARY, NOT_HARDENED, SignedApps, TAKES_DYLD_VARIABLES, WAYS_IN,
    WithLibrary,
};
use takod::app_check::AppRule;

const FAKE_APP: &str = env!("CARGO_BIN_EXE_fake-app");
const IDENTIFIER: &str = "tako-app";
const HOW_TO_FIX: &str = "make run-app";

fn development_apps() -> SignedApps {
    SignedApps::new(FAKE_APP, AppRule::Development)
}

#[test]
fn the_signed_app_can_use_terminals_and_an_unsigned_one_learns_how_to_fix_it() {
    let apps = development_apps();
    let app = apps.signed_for_development();
    assert!(apps.is_admitted(&app));
    let app = apps.unsigned();
    assert!(!apps.is_admitted(&app));
    assert!(apps.refusal(&app).contains(HOW_TO_FIX));
}

#[test]
fn an_ad_hoc_signature_needs_the_hardened_runtime_and_no_way_in() {
    let apps = development_apps();
    let app = apps.signed(IDENTIFIER, HARDENED, &[]);
    assert!(apps.is_admitted(&app));
    let app = apps.signed(IDENTIFIER, NOT_HARDENED, &[]);
    assert!(!apps.is_admitted(&app));
    for entitlement in WAYS_IN {
        let app = apps.signed(IDENTIFIER, HARDENED, &[entitlement]);
        assert!(!apps.is_admitted(&app), "{entitlement}");
        assert!(apps.refusal(&app).contains(HOW_TO_FIX), "{entitlement}");
    }
}

#[test]
fn a_library_inserted_into_the_development_app_gets_no_terminal() {
    let apps = development_apps();
    let refused = WithLibrary {
        library_loaded: true,
        is_admitted: false,
    };
    let kept_out = WithLibrary {
        library_loaded: false,
        is_admitted: true,
    };
    let app = apps.unsigned();
    assert_eq!(apps.start_with_a_library(&app), refused);
    let app = apps.signed(
        IDENTIFIER,
        HARDENED,
        &[TAKES_DYLD_VARIABLES, LOADS_ANY_LIBRARY],
    );
    assert_eq!(apps.start_with_a_library(&app), refused);
    let app = apps.signed_for_development();
    assert_eq!(apps.start_with_a_library(&app), kept_out);
}

#[test]
fn a_signed_copy_in_another_folder_is_refused() {
    let apps = development_apps();
    apps.signed_for_development();
    let copy = apps.signed_in_another_folder();
    assert!(!apps.is_admitted(&copy));
    assert!(!apps.refusal(&copy).contains(HOW_TO_FIX));
}

#[test]
fn an_ad_hoc_signature_doesnt_prove_who_built_the_program_in_the_apps_place() {
    let apps = development_apps();
    let other = apps.signed("com.example.other", HARDENED, &[]);
    assert!(apps.is_admitted(&other));
}
