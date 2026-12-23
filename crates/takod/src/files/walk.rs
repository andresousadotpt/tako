use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::index::walk::each_file;

pub type Paths = Arc<[Box<str>]>;

pub async fn walk(folder: PathBuf) -> io::Result<Paths> {
    let waiting = Arc::new(());
    let walk_waits = Arc::downgrade(&waiting);
    tokio::task::spawn_blocking(move || files_in(&folder, || walk_waits.strong_count() > 0))
        .await
        .unwrap_or_else(|error| Err(error.into()))
}

fn files_in(folder: &Path, is_wanted: impl Fn() -> bool) -> io::Result<Paths> {
    fs::read_dir(folder)?;
    let mut paths: Vec<Box<str>> = each_file(folder)
        .take_while(|_| is_wanted())
        .filter_map(|file| {
            let path = file.strip_prefix(folder).ok()?.to_str()?;
            Some(Box::from(path))
        })
        .collect();
    paths.sort_unstable_by(|one, other| (one.len(), one).cmp(&(other.len(), other)));
    Ok(paths.into())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn folder_with(files: &[&str]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for file in files {
            let path = folder.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        folder
    }

    fn paths_in(folder: &Path) -> Vec<String> {
        let paths = files_in(folder, || true).unwrap();
        paths.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn short_paths_come_first_then_a_to_z() {
        let folder = folder_with(&["src/client.test.ts", "src/client.ts", "b.ts", "a.ts"]);
        assert_eq!(
            paths_in(folder.path()),
            ["a.ts", "b.ts", "src/client.ts", "src/client.test.ts"]
        );
    }

    #[test]
    fn a_link_in_the_folder_leads_nowhere() {
        let outside = folder_with(&["secret.txt"]);
        let folder = folder_with(&["a.ts"]);
        symlink(outside.path(), folder.path().join("linked")).unwrap();
        symlink(
            outside.path().join("secret.txt"),
            folder.path().join("secret"),
        )
        .unwrap();
        assert_eq!(paths_in(folder.path()), ["a.ts"]);
    }

    #[test]
    fn a_folder_you_opened_through_a_link_is_searched() {
        let folder = folder_with(&["a.ts"]);
        let links = tempfile::tempdir().unwrap();
        let link = links.path().join("api");
        symlink(folder.path(), &link).unwrap();
        assert_eq!(paths_in(&link), ["a.ts"]);
    }

    #[test]
    fn a_walk_nobody_waits_for_stops() {
        let folder = folder_with(&["a.ts", "b.ts"]);
        assert!(files_in(folder.path(), || false).unwrap().is_empty());
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        assert!(files_in(&folder.path().join("gone"), || true).is_err());
    }
}
