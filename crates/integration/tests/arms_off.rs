use std::fs;
use std::path::Path;

use serde_json::json;
use tako_integration::arms::{Arms, rpc_error};
use tako_integration::git::repo_with_readme;
use tako_integration::{TestTakod, next_notification_named};
use tako_protocol::arm_file::{ArmFileListParams, ArmIsOff, ArmOffPlace, ArmSetOffParams};
use tako_protocol::{code, method};
use tako_testkit::TempHome;

struct Setup {
    arms: Arms,
    repo: tempfile::TempDir,
}

impl Setup {
    fn new() -> Setup {
        let repo = repo_with_readme("# api\n");
        let takod = TestTakod::start_in(TempHome::new(), |_| {});
        Setup {
            arms: Arms::open(takod, &[repo.path()]),
            repo,
        }
    }

    fn places(&self) -> [ArmOffPlace; 3] {
        [
            ArmOffPlace::Session {
                session: self.arms.session.clone(),
            },
            ArmOffPlace::Repo {
                folder: self.repo.path().to_path_buf(),
            },
            ArmOffPlace::You,
        ]
    }

    fn set(&self, name: &str, is_off: bool, place: &ArmOffPlace) {
        let params = ArmSetOffParams {
            name: name.to_string(),
            is_off,
            place: place.clone(),
        };
        self.arms.app.set_arm_off(&params).unwrap();
    }

    fn off(&self) -> Vec<ArmIsOff> {
        let params = ArmFileListParams {
            folders: vec![self.repo.path().to_path_buf()],
            session: Some(self.arms.session.clone()),
        };
        self.arms.app.list_arm_files(&params).unwrap().off
    }
}

fn holds_the_name(file: &Path) -> bool {
    fs::read_to_string(file).unwrap().contains("skeptic")
}

#[test]
fn an_arm_turns_off_and_on_in_each_place() {
    let setup = Setup::new();
    for place in setup.places() {
        setup.set("skeptic", true, &place);
        next_notification_named(&setup.arms.app, method::ARM_FILE_CHANGED);
        let off = ArmIsOff {
            name: "skeptic".to_string(),
            place: place.clone(),
        };
        assert_eq!(setup.off(), [off]);
        setup.set("skeptic", false, &place);
        assert_eq!(setup.off(), []);
    }
}

#[test]
fn off_everywhere_is_saved_in_your_settings_and_keeps_the_rest() {
    let setup = Setup::new();
    let settings = setup.arms.takod.home().join("settings.yaml");
    fs::write(&settings, "appearance: dark\n").unwrap();
    setup.set("skeptic", true, &ArmOffPlace::You);
    assert!(holds_the_name(&settings));
    assert!(
        fs::read_to_string(&settings)
            .unwrap()
            .starts_with("appearance: dark\n")
    );
}

#[test]
fn a_name_that_no_arm_can_have_is_refused() {
    let setup = Setup::new();
    let params = json!({ "name": "../skeptic", "is_off": true, "place": { "in": "you" } });
    let answer = setup
        .arms
        .app
        .call::<serde_json::Value>(method::ARM_FILE_SET_OFF, Some(params));
    assert_eq!(rpc_error(answer).code, code::INVALID_PARAMS);
}
