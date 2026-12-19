pub fn own_user_id() -> u32 {
    unsafe { libc::getuid() }
}

pub fn is_same_user(peer_user_id: u32, own_user_id: u32) -> bool {
    peer_user_id == own_user_id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admits_the_same_user() {
        assert!(is_same_user(501, 501));
    }

    #[test]
    fn refuses_another_user() {
        assert!(!is_same_user(502, 501));
        assert!(!is_same_user(0, 501));
    }

    #[test]
    fn own_user_id_matches_the_owner_of_a_new_file() {
        use std::os::unix::fs::MetadataExt;
        let file = tempfile::NamedTempFile::new().unwrap();
        assert_eq!(file.as_file().metadata().unwrap().uid(), own_user_id());
    }
}
