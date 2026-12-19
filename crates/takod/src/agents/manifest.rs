use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::atomic;

pub const MANIFEST_FILE: &str = ".tako-manifest.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub files: BTreeMap<String, String>,
    pub links: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Difference {
    Changed(String),
    Extra(String),
    Missing(String),
    NoManifest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    size: u64,
    modified: Option<SystemTime>,
}

#[derive(Debug, Default)]
pub struct HashCache {
    known: HashMap<PathBuf, (Stamp, String)>,
}

#[derive(Debug, Default)]
struct Found {
    files: Vec<(String, PathBuf)>,
    links: BTreeMap<String, String>,
}

struct ToHash {
    relative: String,
    path: PathBuf,
    stamp: Stamp,
}

pub fn record(folder: &Path) -> io::Result<Manifest> {
    let manifest = scan(folder, &mut HashCache::default())?;
    let json = serde_json::to_vec(&manifest).map_err(io::Error::other)?;
    atomic::replace_file(&folder.join(MANIFEST_FILE), &json)?;
    Ok(manifest)
}

pub fn verify(folder: &Path, cache: &mut HashCache) -> io::Result<Result<(), Difference>> {
    let Ok(bytes) = fs::read(folder.join(MANIFEST_FILE)) else {
        return Ok(Err(Difference::NoManifest));
    };
    let Ok(recorded) = serde_json::from_slice::<Manifest>(&bytes) else {
        return Ok(Err(Difference::NoManifest));
    };
    let current = scan(folder, cache)?;
    Ok(first_difference(&recorded, &current).map_or(Ok(()), Err))
}

fn first_difference(recorded: &Manifest, current: &Manifest) -> Option<Difference> {
    let paths: BTreeSet<&String> = recorded
        .files
        .keys()
        .chain(recorded.links.keys())
        .chain(current.files.keys())
        .chain(current.links.keys())
        .collect();
    paths.into_iter().find_map(|path| {
        let was = entry(recorded, path);
        let is = entry(current, path);
        match (was, is) {
            (Some(was), Some(is)) if was == is => None,
            (Some(_), Some(_)) => Some(Difference::Changed(path.clone())),
            (Some(_), None) => Some(Difference::Missing(path.clone())),
            (None, _) => Some(Difference::Extra(path.clone())),
        }
    })
}

fn entry(manifest: &Manifest, path: &str) -> Option<(bool, String)> {
    manifest
        .files
        .get(path)
        .map(|hash| (true, hash.clone()))
        .or_else(|| {
            manifest
                .links
                .get(path)
                .map(|target| (false, target.clone()))
        })
}

fn scan(folder: &Path, cache: &mut HashCache) -> io::Result<Manifest> {
    let mut found = Found::default();
    walk(folder, "", &mut found)?;
    let mut files = BTreeMap::new();
    let mut to_hash = Vec::new();
    for (relative, path) in found.files {
        let stamp = stamp_of(&path)?;
        match cache.known.get(&path) {
            Some((known, hash)) if *known == stamp => {
                files.insert(relative, hash.clone());
            }
            _ => to_hash.push(ToHash {
                relative,
                path,
                stamp,
            }),
        }
    }
    for (file, hash) in hash_all(to_hash)? {
        cache.known.insert(file.path, (file.stamp, hash.clone()));
        files.insert(file.relative, hash);
    }
    Ok(Manifest {
        files,
        links: found.links,
    })
}

fn stamp_of(path: &Path) -> io::Result<Stamp> {
    let metadata = fs::symlink_metadata(path)?;
    Ok(Stamp {
        size: metadata.len(),
        modified: metadata.modified().ok(),
    })
}

fn walk(folder: &Path, prefix: &str, found: &mut Found) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = format!("{prefix}{name}");
        if relative == MANIFEST_FILE {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            let target = fs::read_link(entry.path())?;
            found
                .links
                .insert(relative, target.to_string_lossy().into_owned());
        } else if kind.is_dir() {
            walk(&entry.path(), &format!("{relative}/"), found)?;
        } else {
            found.files.push((relative, entry.path()));
        }
    }
    Ok(())
}

fn hash_all(files: Vec<ToHash>) -> io::Result<Vec<(ToHash, String)>> {
    let workers = thread::available_parallelism().map_or(1, usize::from);
    let chunk_size = files.len().div_ceil(workers).max(1);
    let mut chunks: Vec<Vec<ToHash>> = Vec::new();
    let mut files = files.into_iter().peekable();
    while files.peek().is_some() {
        chunks.push(files.by_ref().take(chunk_size).collect());
    }
    thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|chunk| scope.spawn(move || hash_chunk(chunk)))
            .collect();
        let mut hashed = Vec::new();
        for handle in handles {
            let chunk = handle
                .join()
                .map_err(|_| io::Error::other("a hash thread panicked"))??;
            hashed.extend(chunk);
        }
        Ok(hashed)
    })
}

fn hash_chunk(chunk: Vec<ToHash>) -> io::Result<Vec<(ToHash, String)>> {
    chunk
        .into_iter()
        .map(|file| {
            let hash = hash_file(&file.path)?;
            Ok((file, hash))
        })
        .collect()
}

fn hash_file(path: &Path) -> io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(File::open(path)?)?;
    Ok(hasher.finalize().to_hex().to_string())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn installed() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        let package = folder.path().join("node_modules/adapter/dist");
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("index.js"), "run()\n").unwrap();
        fs::write(folder.path().join("package.json"), "{}\n").unwrap();
        fs::create_dir(folder.path().join("node_modules/.bin")).unwrap();
        symlink(
            "../adapter/dist/index.js",
            folder.path().join("node_modules/.bin/adapter"),
        )
        .unwrap();
        record(folder.path()).unwrap();
        folder
    }

    fn check(folder: &tempfile::TempDir) -> Result<(), Difference> {
        verify(folder.path(), &mut HashCache::default()).unwrap()
    }

    #[test]
    fn records_every_file_and_link() {
        let folder = installed();
        let manifest = scan(folder.path(), &mut HashCache::default()).unwrap();
        assert_eq!(
            manifest.files.keys().collect::<Vec<_>>(),
            ["node_modules/adapter/dist/index.js", "package.json"]
        );
        assert_eq!(
            manifest.links["node_modules/.bin/adapter"],
            "../adapter/dist/index.js"
        );
        assert_eq!(
            manifest.files["package.json"],
            blake3::hash(b"{}\n").to_hex().to_string()
        );
    }

    #[test]
    fn an_untouched_install_passes() {
        assert_eq!(check(&installed()), Ok(()));
    }

    #[test]
    fn a_changed_file_fails_and_is_named() {
        let folder = installed();
        fs::write(
            folder.path().join("node_modules/adapter/dist/index.js"),
            "steal()\n",
        )
        .unwrap();
        assert_eq!(
            check(&folder),
            Err(Difference::Changed(
                "node_modules/adapter/dist/index.js".to_string()
            ))
        );
    }

    #[test]
    fn an_extra_file_fails() {
        let folder = installed();
        fs::write(folder.path().join("node_modules/adapter/extra.js"), "x").unwrap();
        assert_eq!(
            check(&folder),
            Err(Difference::Extra(
                "node_modules/adapter/extra.js".to_string()
            ))
        );
    }

    #[test]
    fn a_missing_file_fails() {
        let folder = installed();
        fs::remove_file(folder.path().join("package.json")).unwrap();
        assert_eq!(
            check(&folder),
            Err(Difference::Missing("package.json".to_string()))
        );
    }

    #[test]
    fn a_moved_link_fails() {
        let folder = installed();
        let link = folder.path().join("node_modules/.bin/adapter");
        fs::remove_file(&link).unwrap();
        symlink("/tmp/evil.js", &link).unwrap();
        assert_eq!(
            check(&folder),
            Err(Difference::Changed("node_modules/.bin/adapter".to_string()))
        );
    }

    #[test]
    fn the_cache_still_sees_a_change_in_size() {
        let folder = installed();
        let mut cache = HashCache::default();
        assert_eq!(verify(folder.path(), &mut cache).unwrap(), Ok(()));
        fs::write(folder.path().join("package.json"), "{\"a\": 1}\n").unwrap();
        assert_eq!(
            verify(folder.path(), &mut cache).unwrap(),
            Err(Difference::Changed("package.json".to_string()))
        );
    }

    #[test]
    fn the_cache_skips_files_it_already_hashed() {
        let folder = installed();
        let mut cache = HashCache::default();
        verify(folder.path(), &mut cache).unwrap().unwrap();
        let path = folder.path().join("package.json");
        let (stamp, _) = cache.known[&path].clone();
        cache
            .known
            .insert(path, (stamp, "a stale hash".to_string()));
        assert_eq!(
            verify(folder.path(), &mut cache).unwrap(),
            Err(Difference::Changed("package.json".to_string()))
        );
    }

    #[test]
    fn a_folder_with_no_manifest_fails() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(check(&folder), Err(Difference::NoManifest));
    }
}
