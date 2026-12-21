use tako_protocol::terminal::SNAPSHOT_VERSION;
use tako_terminal::library_version;

#[test]
fn a_new_library_version_needs_a_new_protocol() {
    assert_eq!(
        SNAPSHOT_VERSION,
        format!("libghostty-vt {}", library_version())
    );
}
