#![cfg(target_os = "macos")]

use tako_integration::signed_apps::{
    HARDENED, LOADS_ANY_LIBRARY, NOT_HARDENED, SignedApps, TAKES_DYLD_VARIABLES, WAYS_IN,
    WithLibrary,
};
use takod::app_check::AppRule;

const FAKE_APP: &str = env!("CARGO_BIN_EXE_fake-app");
const IDENTIFIER: &str = "com.example.fake-app";
const USES_THE_MICROPHONE: &str = "com.apple.security.device.audio-input";

fn apps_with_our_signature() -> SignedApps {
    SignedApps::new(
        FAKE_APP,
        AppRule::Signed {
            requirement: format!(r#"identifier "{IDENTIFIER}""#),
        },
    )
}

#[test]
fn the_app_needs_its_own_signature_and_the_hardened_runtime() {
    let apps = apps_with_our_signature();
    for (identifier, options, is_right) in [
        (IDENTIFIER, HARDENED, true),
        (IDENTIFIER, NOT_HARDENED, false),
        ("com.example.other", HARDENED, false),
    ] {
        let app = apps.signed(identifier, options, &[USES_THE_MICROPHONE]);
        assert_eq!(apps.is_admitted(&app), is_right, "{identifier}, {options}");
    }
}

#[test]
fn an_app_that_lets_other_code_in_is_refused() {
    let apps = apps_with_our_signature();
    for entitlement in WAYS_IN {
        let app = apps.signed(IDENTIFIER, HARDENED, &[entitlement]);
        assert!(!apps.is_admitted(&app), "{entitlement}");
    }
}

#[test]
fn a_library_inserted_into_the_app_gets_no_terminal() {
    let apps = apps_with_our_signature();
    let open: &[&str] = &[TAKES_DYLD_VARIABLES, LOADS_ANY_LIBRARY];
    let refused = WithLibrary {
        library_loaded: true,
        is_admitted: false,
    };
    for (options, entitlements, expected) in [
        (HARDENED, &[][..], WithLibrary::in_an_app_with_no_way_in()),
        (HARDENED, open, refused),
        (NOT_HARDENED, &[][..], refused),
    ] {
        let app = apps.signed(IDENTIFIER, options, entitlements);
        assert_eq!(
            apps.start_with_a_library(&app),
            expected,
            "{options}, {entitlements:?}"
        );
    }
}
