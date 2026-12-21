use sha2::{Digest, Sha256};

pub const ARCHIVE_SHA256: &str = "b5f38b438b152a9814ecb17b97b8303e61a56533613034f4486af4395def236a";

pub fn check_sha256(archive: &[u8]) -> Result<(), String> {
    let found: String = Sha256::digest(archive)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if found == ARCHIVE_SHA256 {
        Ok(())
    } else {
        Err(format!(
            "wrong sha256. Expected {ARCHIVE_SHA256}, found {found}."
        ))
    }
}
