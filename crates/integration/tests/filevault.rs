use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tako_integration::{FixedFileVault, TestTakod};
use tako_protocol::storage::FileVaultState;
use tako_protocol::types::ClientKind;
use tako_testkit::TempHome;
use takod::DiskEncryption;

fn with_filevault(state: FileVaultState) -> impl FnOnce(&mut takod::Config) {
    move |config| config.disk_encryption = Arc::new(FixedFileVault(state))
}

#[test]
fn warns_once_on_first_run_when_filevault_is_off() {
    let home = TempHome::new();
    fs::remove_dir(home.path()).unwrap();
    let takod = TestTakod::start_in(home, with_filevault(FileVaultState::Off));
    let app = takod.connect_as(ClientKind::App);

    let first = app.check_filevault().unwrap();
    assert_eq!(first.state, FileVaultState::Off);
    assert!(first.warn);

    let second = app.check_filevault().unwrap();
    assert_eq!(second.state, FileVaultState::Off);
    assert!(!second.warn);
}

#[test]
fn an_existing_home_gets_no_warning() {
    let takod = TestTakod::start_with(with_filevault(FileVaultState::Off));
    let app = takod.connect_as(ClientKind::App);
    let result = app.check_filevault().unwrap();
    assert_eq!(result.state, FileVaultState::Off);
    assert!(!result.warn);
}

#[test]
fn filevault_on_gets_no_warning() {
    let home = TempHome::new();
    fs::remove_dir(home.path()).unwrap();
    let takod = TestTakod::start_in(home, with_filevault(FileVaultState::On));
    let app = takod.connect_as(ClientKind::App);
    assert!(!app.check_filevault().unwrap().warn);
}

#[derive(Debug)]
struct Switched(AtomicBool);

impl DiskEncryption for Switched {
    fn filevault(&self) -> FileVaultState {
        if self.0.load(Ordering::Relaxed) {
            FileVaultState::On
        } else {
            FileVaultState::Off
        }
    }
}

#[test]
fn a_later_check_sees_that_you_turned_filevault_on() {
    let disk = Arc::new(Switched(AtomicBool::new(false)));
    let checked = Arc::clone(&disk);
    let takod = TestTakod::start_with(move |config| config.disk_encryption = checked);
    let app = takod.connect_as(ClientKind::App);
    assert_eq!(app.check_filevault().unwrap().state, FileVaultState::Off);
    disk.0.store(true, Ordering::Relaxed);
    assert_eq!(app.check_filevault().unwrap().state, FileVaultState::On);
}
