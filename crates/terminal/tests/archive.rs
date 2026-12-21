#[path = "../build/archive.rs"]
mod archive;

#[test]
fn an_archive_with_another_sha256_is_refused() {
    let refusal = archive::check_sha256(b"abc").unwrap_err();
    let sha256_of_abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert!(refusal.contains(sha256_of_abc), "{refusal}");
    assert!(refusal.contains(archive::ARCHIVE_SHA256), "{refusal}");
}
