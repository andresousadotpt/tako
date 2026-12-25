use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::index::walk::{IgnoreRules, each_file};

pub type Paths = Arc<[Box<str>]>;

#[derive(Debug, Clone)]
pub struct FolderFiles {
    pub paths: Paths,
    pub is_cut_short: bool,
}

pub async fn walk(
    folder: PathBuf,
    rules: IgnoreRules,
    max_files: usize,
) -> io::Result<FolderFiles> {
    let waiting = Arc::new(());
    let walk_waits = Arc::downgrade(&waiting);
    let is_wanted = move || walk_waits.strong_count() > 0;
    tokio::task::spawn_blocking(move || files_in(&folder, rules, max_files, is_wanted))
        .await
        .unwrap_or_else(|error| Err(error.into()))
}

fn files_in(
    folder: &Path,
    rules: IgnoreRules,
    max_files: usize,
    is_wanted: impl Fn() -> bool,
) -> io::Result<FolderFiles> {
    fs::read_dir(folder)?;
    let mut found = each_file(folder, rules)
        .take_while(|_| is_wanted())
        .filter_map(|file| {
            let path = file.strip_prefix(folder).ok()?.to_str()?;
            Some(Box::from(path))
        });
    let mut paths: Vec<Box<str>> = found.by_ref().take(max_files).collect();
    let is_cut_short = found.next().is_some();
    paths.sort_unstable_by(|one, other| (one.len(), one).cmp(&(other.len(), other)));
    Ok(FolderFiles {
        paths: paths.into(),
        is_cut_short,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::os::unix::fs::symlink;

    use tako_protocol::file::MAX_FILES_PER_FOLDER;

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
        let files = files_in(
            folder,
            IgnoreRules::AlsoFromAbove,
            MAX_FILES_PER_FOLDER,
            || true,
        )
        .unwrap();
        files.paths.iter().map(ToString::to_string).collect()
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
    fn a_scratch_folder_doesnt_follow_the_rules_of_a_repo_above() {
        let home = folder_with(&[".git/HEAD", "scratch/session/a.ts"]);
        fs::write(home.path().join(".gitignore"), "*\n").unwrap();
        let scratch = home.path().join("scratch/session");
        let rules = IgnoreRules::of(home.path(), &scratch);
        let files = files_in(&scratch, rules, MAX_FILES_PER_FOLDER, || true).unwrap();
        assert_eq!(files.paths.len(), 1);
        assert!(paths_in(&scratch).is_empty());
    }

    #[test]
    fn a_walk_nobody_waits_for_stops() {
        let folder = folder_with(&["a.ts", "b.ts"]);
        let files = files_in(
            folder.path(),
            IgnoreRules::AlsoFromAbove,
            MAX_FILES_PER_FOLDER,
            || false,
        )
        .unwrap();
        assert!(files.paths.is_empty());
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let gone = folder.path().join("gone");
        assert!(
            files_in(
                &gone,
                IgnoreRules::AlsoFromAbove,
                MAX_FILES_PER_FOLDER,
                || true
            )
            .is_err()
        );
    }

    #[test]
    fn a_walk_stops_at_the_limit_and_says_so() {
        let folder = folder_with(&["a.ts", "b.ts", "src/c.ts"]);
        for (max_files, kept, is_cut_short) in [(2, 2, true), (3, 3, false), (4, 3, false)] {
            let files = files_in(folder.path(), IgnoreRules::AlsoFromAbove, max_files, || {
                true
            })
            .unwrap();
            assert_eq!(files.paths.len(), kept, "limit {max_files}");
            assert_eq!(files.is_cut_short, is_cut_short, "limit {max_files}");
        }
    }

    #[test]
    fn a_walk_looks_at_one_file_more_than_the_limit() {
        let folder = folder_with(&["a.ts", "b.ts", "c.ts", "d.ts", "e.ts"]);
        let looked_at = Cell::new(0);
        let count = || {
            looked_at.set(looked_at.get() + 1);
            true
        };
        assert!(
            files_in(folder.path(), IgnoreRules::AlsoFromAbove, 2, count)
                .unwrap()
                .is_cut_short
        );
        assert_eq!(looked_at.get(), 3);
    }
}
