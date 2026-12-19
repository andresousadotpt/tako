use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

use crate::layout::FOLDER_MODE;

pub fn create(folder: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(folder)
}

pub fn remove(folder: &Path) {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            tracing::warn!(%error, folder = %folder.display(), "can't delete an arm's temp folder");
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::MetadataExt;

    use super::*;

    #[test]
    fn makes_a_private_folder_and_deletes_it() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("tako/arms/fake-1");
        create(&folder).unwrap();
        assert_eq!(fs::metadata(&folder).unwrap().mode() & 0o777, FOLDER_MODE);
        assert_eq!(
            fs::metadata(temp.path().join("tako")).unwrap().mode() & 0o777,
            FOLDER_MODE
        );
        remove(&folder);
        assert!(!folder.exists());
        remove(&folder);
    }
}
