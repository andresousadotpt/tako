use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use tako_protocol::worktree::ChangedFile;

use super::MAX_FILES;
use super::reading::Reading;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub reading: Reading,
    pub revision: u64,
    file_revisions: BTreeMap<String, u64>,
}

impl Snapshot {
    pub fn next(previous: Option<&Snapshot>, reading: Reading, now: u64) -> Snapshot {
        let Some(previous) = previous else {
            return Snapshot::numbered(reading, now, |_| None);
        };
        if previous.reading == reading {
            return previous.clone();
        }
        let revision = now.max(previous.revision + 1);
        let kept: BTreeMap<String, u64> = reading
            .files
            .iter()
            .filter(|(path, file)| previous.reading.files.get(*path) == Some(file))
            .filter_map(|(path, _)| {
                let revision = previous.file_revisions.get(path)?;
                Some((path.clone(), *revision))
            })
            .collect();
        Snapshot::numbered(reading, revision, |path| kept.get(path).copied())
    }

    fn numbered(reading: Reading, revision: u64, kept: impl Fn(&str) -> Option<u64>) -> Snapshot {
        let file_revisions = reading
            .files
            .keys()
            .map(|path| (path.clone(), kept(path).unwrap_or(revision)))
            .collect();
        Snapshot {
            reading,
            revision,
            file_revisions,
        }
    }

    pub fn files(&self) -> Vec<ChangedFile> {
        self.reading
            .files
            .values()
            .take(MAX_FILES)
            .map(|file| ChangedFile {
                path: file.change.path.clone(),
                old_path: file.change.old_path.clone(),
                status: file.change.status,
                added: file.change.added,
                removed: file.change.removed,
                uncommitted: self.reading.is_uncommitted(&file.change),
                revision: self.file_revision(&file.change.path),
            })
            .collect()
    }

    pub fn more_files(&self) -> u32 {
        let more = self.reading.files.len().saturating_sub(MAX_FILES);
        u32::try_from(more).unwrap_or(u32::MAX)
    }

    pub fn file_revision(&self, path: &str) -> u64 {
        self.file_revisions
            .get(path)
            .copied()
            .unwrap_or(self.revision)
    }
}

pub fn milliseconds_now() -> u64 {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(since_epoch.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use tako_protocol::worktree::FileStatus;

    use super::super::reading::File;
    use super::*;
    use crate::git::changes::{Change, Modes};

    fn reading(files: &[(&str, u32)]) -> Reading {
        Reading {
            head: "9f2c1e0".to_string(),
            files: files
                .iter()
                .map(|(path, added)| {
                    let change = Change {
                        path: path.to_string(),
                        old_path: None,
                        status: FileStatus::Modified,
                        added: *added,
                        removed: 0,
                        modes: Modes::default(),
                        submodule_commit: None,
                    };
                    let file = File {
                        change,
                        on_disk: None,
                    };
                    (path.to_string(), file)
                })
                .collect(),
            ..Reading::default()
        }
    }

    fn revisions(snapshot: &Snapshot) -> Vec<(String, u64)> {
        snapshot
            .files()
            .into_iter()
            .map(|file| (file.path, file.revision))
            .collect()
    }

    #[test]
    fn the_same_reading_keeps_its_revision() {
        let first = Snapshot::next(None, reading(&[("a.txt", 1)]), 100);
        let again = Snapshot::next(Some(&first), reading(&[("a.txt", 1)]), 200);
        assert_eq!(again, first);
    }

    #[test]
    fn only_a_file_that_changed_gets_the_new_revision() {
        let first = Snapshot::next(None, reading(&[("a.txt", 1), ("b.txt", 1)]), 100);
        let next = Snapshot::next(
            Some(&first),
            reading(&[("a.txt", 1), ("b.txt", 2), ("c.txt", 1)]),
            200,
        );
        assert_eq!(next.revision, 200);
        assert_eq!(
            revisions(&next),
            [
                ("a.txt".to_string(), 100),
                ("b.txt".to_string(), 200),
                ("c.txt".to_string(), 200),
            ]
        );
    }

    #[test]
    fn a_clock_that_goes_back_still_gives_a_higher_revision() {
        let first = Snapshot::next(None, reading(&[]), 100);
        let next = Snapshot::next(Some(&first), reading(&[("a.txt", 1)]), 50);
        assert_eq!(next.revision, 101);
    }

    #[test]
    fn a_long_list_says_how_many_files_it_leaves_out() {
        let names: Vec<String> = (0..MAX_FILES + 3).map(|n| format!("{n}.txt")).collect();
        let files: Vec<(&str, u32)> = names.iter().map(|name| (name.as_str(), 1)).collect();
        let snapshot = Snapshot::next(None, reading(&files), 100);
        assert_eq!(snapshot.files().len(), MAX_FILES);
        assert_eq!(snapshot.more_files(), 3);
    }
}
