use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use tako_protocol::diff::{ChangedWords, FileDiff};
use tako_protocol::types::SessionId;

const MAX_DIFFS: usize = 200;
const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub session: SessionId,
    pub worktree: PathBuf,
    pub path: String,
    pub revision: u64,
}

#[derive(Debug, Default)]
pub struct DiffCache {
    newest_first: Mutex<VecDeque<(Key, FileDiff)>>,
}

impl DiffCache {
    pub fn get(&self, key: &Key) -> Option<FileDiff> {
        let mut diffs = self.diffs();
        let index = diffs.iter().position(|(kept, _)| kept == key)?;
        let found = diffs.remove(index)?;
        let diff = found.1.clone();
        diffs.push_front(found);
        Some(diff)
    }

    pub fn keep(&self, key: Key, diff: FileDiff) {
        let mut diffs = self.diffs();
        diffs.retain(|(kept, _)| *kept != key);
        diffs.push_front((key, diff));
        let mut bytes = 0;
        let fits = diffs
            .iter()
            .take(MAX_DIFFS)
            .take_while(|(_, diff)| {
                bytes += size(diff);
                bytes <= MAX_BYTES
            })
            .count();
        diffs.truncate(fits);
    }

    fn diffs(&self) -> MutexGuard<'_, VecDeque<(Key, FileDiff)>> {
        self.newest_first
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

fn size(diff: &FileDiff) -> usize {
    diff.patch.len() + diff.words.len() * size_of::<ChangedWords>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(revision: usize) -> Key {
        Key {
            session: SessionId("api".to_string()),
            worktree: PathBuf::from("/worktrees/writer-1"),
            path: "a.txt".to_string(),
            revision: revision as u64,
        }
    }

    fn diff_of(bytes: usize) -> FileDiff {
        FileDiff {
            patch: "a".repeat(bytes),
            ..FileDiff::default()
        }
    }

    #[test]
    fn drops_the_diff_nobody_read_for_the_longest_time() {
        let cache = DiffCache::default();
        for revision in 0..MAX_DIFFS {
            cache.keep(key(revision), diff_of(1));
        }
        assert!(cache.get(&key(0)).is_some());
        cache.keep(key(MAX_DIFFS), diff_of(1));
        assert!(cache.get(&key(0)).is_some());
        assert!(cache.get(&key(1)).is_none());
    }

    #[test]
    fn big_diffs_dont_fill_the_memory() {
        let cache = DiffCache::default();
        for revision in 0..3 {
            cache.keep(key(revision), diff_of(MAX_BYTES / 2));
        }
        assert!(cache.get(&key(0)).is_none());
        assert!(cache.get(&key(1)).is_some());
        assert!(cache.get(&key(2)).is_some());
    }
}
