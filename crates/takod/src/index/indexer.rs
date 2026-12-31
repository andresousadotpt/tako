use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use tako_protocol::index::{DocKind, RootKind};

use crate::index::chunks::{self, MAX_CODE_FILE_BYTES};
use crate::index::code::ChunkPlace;
use crate::index::store::{FileStamp, Root, Store, StoreResult};
use crate::index::{docs, notes, walk};
use crate::notes::file::first_bytes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Unchanged,
    Indexed,
    Removed,
    Skipped,
}

pub fn index_path(store: &mut Store, root: &Root, path: &Path) -> StoreResult<Outcome> {
    let Some(relative) = relative_text(root, path) else {
        return Ok(Outcome::Skipped);
    };
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => index_file(store, root, path, &relative, &metadata),
        Ok(_) => Ok(Outcome::Skipped),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            store.remove_files(root, &relative)?;
            Ok(Outcome::Removed)
        }
        Err(error) => Err(error.into()),
    }
}

pub fn relative_text(root: &Root, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(&root.path).ok()?;
    let text = relative.to_str()?;
    (!text.is_empty()).then(|| text.to_string())
}

fn index_file(
    store: &mut Store,
    root: &Root,
    path: &Path,
    relative: &str,
    metadata: &Metadata,
) -> StoreResult<Outcome> {
    let doc_place = match root.kind {
        RootKind::Tako => docs::place(Path::new(relative)),
        RootKind::Library => None,
    };
    let is_note = doc_place
        .as_ref()
        .is_some_and(|place| place.kind == DocKind::Note);
    let indexable = match root.kind {
        RootKind::Tako => doc_place.is_some() && !walk::goes_through_a_link(&root.path, path),
        RootKind::Library => metadata.len() <= MAX_CODE_FILE_BYTES,
    };
    if !indexable {
        store.remove_files(root, relative)?;
        return Ok(Outcome::Skipped);
    }
    let stamp = stamp(metadata);
    let known = store.known_file(root, relative)?;
    if known.as_ref().is_some_and(|known| known.stamp == stamp) {
        return Ok(Outcome::Unchanged);
    }
    let bytes = if is_note {
        first_bytes(path)?
    } else {
        fs::read(path)?
    };
    let hash = blake3::hash(&bytes);
    if let Some(known) = known.filter(|known| known.hash == hash.as_bytes()) {
        store.update_stamp(known.id, stamp)?;
        if is_note {
            store.note_changed();
        }
        return Ok(Outcome::Unchanged);
    }
    if root.kind == RootKind::Library && chunks::is_binary(&bytes) {
        store.remove_files(root, relative)?;
        return Ok(Outcome::Skipped);
    }
    let text = String::from_utf8_lossy(&bytes);
    let file_id = store.save_file(root, relative, stamp, hash.as_bytes())?;
    match doc_place {
        Some(place) if is_note => store.save_doc(file_id, &notes::read(place, path, &bytes))?,
        Some(place) => store.save_doc(file_id, &docs::read(place, path, &text))?,
        None => save_code(store, root, relative, file_id, &text)?,
    }
    Ok(Outcome::Indexed)
}

fn save_code(
    store: &mut Store,
    root: &Root,
    relative: &str,
    file_id: i64,
    text: &str,
) -> StoreResult<()> {
    let chunks = chunks::cut(&root.repo_key(), relative, text);
    let place = ChunkPlace {
        repo: root.repo.as_deref(),
        path: relative,
        lang: chunks::language(Path::new(relative)),
    };
    store.save_chunks(file_id, &place, &chunks)
}

fn stamp(metadata: &Metadata) -> FileStamp {
    FileStamp {
        size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
        mtime_ns: metadata
            .mtime()
            .saturating_mul(1_000_000_000)
            .saturating_add(metadata.mtime_nsec()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::cache::CacheFolder;

    struct Library {
        _cache: tempfile::TempDir,
        folder: tempfile::TempDir,
        store: Store,
        root: Root,
    }

    impl Library {
        fn new() -> Library {
            let cache = tempfile::tempdir().unwrap();
            let folder = tempfile::tempdir().unwrap();
            let cache_folder = CacheFolder::new(cache.path().join("tako"));
            cache_folder.create().unwrap();
            let store = Store::open(cache_folder).unwrap();
            let root = store
                .add_root(
                    folder.path(),
                    RootKind::Library,
                    Some("github.com/acme/api"),
                )
                .unwrap();
            Library {
                _cache: cache,
                folder,
                store,
                root,
            }
        }

        fn save(&mut self, text: &str) -> Vec<(chunks::ChunkId, u32, u32)> {
            let path = self.folder.path().join("lib.rs");
            std::fs::write(&path, text).unwrap();
            index_path(&mut self.store, &self.root, &path).unwrap();
            self.store.commit().unwrap();
            self.store.chunk_lines()
        }
    }

    fn lines(range: std::ops::RangeInclusive<usize>, word: &str) -> String {
        range.map(|line| format!("{word} {line}\n")).collect()
    }

    #[test]
    fn a_changed_function_changes_only_its_chunk() {
        let mut library = Library::new();
        let before = library.save(&lines(1..=130, "line"));
        let changed = format!(
            "{}{}{}",
            lines(1..=60, "line"),
            lines(61..=120, "edited"),
            lines(121..=130, "line")
        );
        let after = library.save(&changed);
        assert_eq!(after.len(), 3);
        assert_eq!(after[0], before[0]);
        assert_ne!(after[1].0, before[1].0);
        assert_eq!(after[2], before[2]);
    }

    #[test]
    fn code_that_only_moved_keeps_its_chunk_ids() {
        let mut library = Library::new();
        let before = library.save(&lines(1..=60, "line"));
        let after = library.save(&format!(
            "{}{}",
            lines(1..=60, "new"),
            lines(1..=60, "line")
        ));
        assert_eq!(after.len(), 2);
        assert_eq!(after[1], (before[0].0, 61, 120));
    }

    #[test]
    fn an_unchanged_file_is_not_read_again() {
        let mut library = Library::new();
        let path = library.folder.path().join("lib.rs");
        std::fs::write(&path, "fn main() {}\n").unwrap();
        let first = index_path(&mut library.store, &library.root, &path).unwrap();
        let second = index_path(&mut library.store, &library.root, &path).unwrap();
        assert_eq!((first, second), (Outcome::Indexed, Outcome::Unchanged));
    }

    #[test]
    fn a_binary_file_is_skipped() {
        let mut library = Library::new();
        let path = library.folder.path().join("image.png");
        std::fs::write(&path, b"PNG\0data").unwrap();
        let outcome = index_path(&mut library.store, &library.root, &path).unwrap();
        assert_eq!(outcome, Outcome::Skipped);
    }
}
