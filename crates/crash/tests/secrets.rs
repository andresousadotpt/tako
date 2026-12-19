use std::fs;

use tako_crash::{CrashReport, Program};
use tako_platform::secrets::{self, SecretStore};
use tako_redact::REDACTED;
use tako_testkit::{MemorySecretStore, TempHome};

#[test]
fn a_saved_report_holds_no_value_from_the_secret_store() {
    let home = TempHome::new();
    let store = MemorySecretStore::new();
    let value = "words-that-match-no-rule";
    store.set("integration", value).unwrap();
    let known_values = secrets::values(&store).unwrap();

    let trace = format!("Thread 'main' panicked:\nsent {value} to the server\n");
    let report = CrashReport::new(Program::Takod, trace).scrubbed(&known_values, None);
    let path = tako_crash::save(home.path(), &report).unwrap();

    let text = fs::read_to_string(path).unwrap();
    assert!(!text.contains(value));
    assert!(text.contains(&format!("sent {REDACTED} to the server")));
}
