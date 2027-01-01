use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::Path;

use super::changes::IndexOfACommit;
use super::fields::{self, Fields};
use super::{Extra, Git, GitError};

const NO_FILTER: [&str; 2] = ["unspecified", "unset"];

pub fn size(git: &Git, worktree: &Path, commit: &str, path: &str) -> Result<u64, GitError> {
    let args = ["cat-file", "-s", &object(commit, path)];
    let printed = git.read_line(worktree, &args)?;
    printed.parse().map_err(|_| fields::unreadable(&args))
}

pub fn content(git: &Git, worktree: &Path, commit: &str, path: &str) -> Result<Vec<u8>, GitError> {
    git.read(worktree, &["cat-file", "--filters", &object(commit, path)])
}

pub fn content_as_committed(
    git: &Git,
    worktree: &Path,
    commit: &str,
    path: &str,
) -> Result<Vec<u8>, GitError> {
    git.read(worktree, &["cat-file", "blob", &object(commit, path)])
}

#[derive(Debug, Clone, Copy)]
pub struct TextLimits {
    pub file: u64,
    pub total: u64,
}

pub fn texts(
    git: &Git,
    folder: &Path,
    commit: &str,
    paths: &[&str],
    limits: TextLimits,
) -> Result<BTreeMap<String, Vec<u8>>, GitError> {
    let mut left = limits.total;
    let mut wanted = Vec::new();
    let paths: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|path| !path.contains('\n'))
        .collect();
    let objects = paths.iter().map(|path| object(commit, path));
    let printed = batch(git, folder, "--batch-check", objects)?;
    let headers = String::from_utf8_lossy(&printed);
    for (path, header) in paths.iter().zip(headers.lines()) {
        let Some(blob) = Blob::parse(header) else {
            continue;
        };
        if blob.size <= limits.file && blob.size <= left {
            left -= blob.size;
            wanted.push((*path, blob));
        }
    }
    let ids = wanted.iter().map(|(_, blob)| blob.id.clone());
    let printed = batch(git, folder, "--batch", ids)?;
    let mut rest = printed.as_slice();
    let mut texts = BTreeMap::new();
    for (path, blob) in wanted {
        let content = next_content(&mut rest, blob.size)
            .ok_or_else(|| fields::unreadable(&["cat-file", "--batch"]))?;
        texts.insert(path.to_string(), content.to_vec());
    }
    Ok(texts)
}

pub fn files_in(
    git: &Git,
    folder: &Path,
    commit: &str,
    paths: &BTreeSet<String>,
) -> Result<BTreeSet<String>, GitError> {
    let on_one_line = paths.iter().filter(|path| !path.contains('\n'));
    let paths: Vec<&String> = on_one_line.collect();
    let objects = paths.iter().map(|path| object(commit, path));
    let printed = batch(git, folder, "--batch-check", objects)?;
    let headers = String::from_utf8_lossy(&printed);
    let found = paths.into_iter().zip(headers.lines());
    Ok(found
        .filter(|(_, header)| Blob::parse(header).is_some())
        .map(|(path, _)| path.clone())
        .collect())
}

pub fn blobs(
    git: &Git,
    folder: &Path,
    ids: &BTreeSet<&str>,
) -> Result<BTreeMap<String, Vec<u8>>, GitError> {
    let printed = batch(
        git,
        folder,
        "--batch",
        ids.iter().map(|id| (*id).to_string()),
    )?;
    let unreadable = || fields::unreadable(&["cat-file", "--batch"]);
    let mut rest = printed.as_slice();
    let mut blobs = BTreeMap::new();
    for id in ids {
        let header = rest.split(|byte| *byte == b'\n').next();
        let header = header.and_then(|header| std::str::from_utf8(header).ok());
        let blob = header.and_then(Blob::parse).ok_or_else(unreadable)?;
        let content = next_content(&mut rest, blob.size).ok_or_else(unreadable)?;
        blobs.insert((*id).to_string(), content.to_vec());
    }
    Ok(blobs)
}

struct Blob {
    id: String,
    size: u64,
}

impl Blob {
    fn parse(header: &str) -> Option<Blob> {
        let mut parts = header.split(' ');
        let id = parts.next()?.to_string();
        let is_blob = parts.next()? == "blob";
        let size = parts.next()?.parse().ok()?;
        (is_blob && parts.next().is_none()).then_some(Blob { id, size })
    }
}

fn batch(
    git: &Git,
    folder: &Path,
    mode: &str,
    objects: impl Iterator<Item = String>,
) -> Result<Vec<u8>, GitError> {
    let input: Vec<u8> = objects
        .flat_map(|object| [object.into_bytes(), vec![b'\n']])
        .flatten()
        .collect();
    if input.is_empty() {
        return Ok(Vec::new());
    }
    let extra = Extra {
        input: Some(input),
        ..Extra::default()
    };
    git.read_with(folder, &["cat-file", mode], extra)
}

fn next_content<'a>(rest: &mut &'a [u8], size: u64) -> Option<&'a [u8]> {
    let header_end = rest.iter().position(|byte| *byte == b'\n')?;
    let after_header = &rest[header_end + 1..];
    let (content, after) = after_header.split_at_checked(usize::try_from(size).ok()?)?;
    *rest = after.strip_prefix(b"\n")?;
    Some(content)
}

fn object(commit: &str, path: &str) -> String {
    format!("{commit}:{path}")
}

pub fn has_filter(git: &Git, worktree: &Path, paths: &[&str]) -> Result<bool, GitError> {
    Ok(is_any_set(&filters(git, worktree, paths)?))
}

pub fn has_filter_in(
    git: &Git,
    folder: &Path,
    commit: &str,
    paths: &[&str],
) -> Result<bool, GitError> {
    let index = IndexOfACommit::read(git, folder, commit)?;
    let filters = filters_with(git, folder, &["--cached"], &index.env(), paths)?;
    Ok(is_any_set(&filters))
}

fn is_any_set(filters: &[String]) -> bool {
    filters
        .iter()
        .any(|value| !NO_FILTER.contains(&value.as_str()))
}

pub fn filters(git: &Git, worktree: &Path, paths: &[&str]) -> Result<Vec<String>, GitError> {
    filters_with(git, worktree, &[], &[], paths)
}

fn filters_with(
    git: &Git,
    folder: &Path,
    options: &[&str],
    env: &[(&str, &OsStr)],
    paths: &[&str],
) -> Result<Vec<String>, GitError> {
    let extra = Extra {
        env,
        input: Some(fields::joined(paths.iter().copied())),
        ..Extra::default()
    };
    let args = [&["check-attr"], options, &["-z", "--stdin", "filter"]].concat();
    let printed = git.read_with(folder, &args, extra)?;
    Ok(Fields::new(&printed).skip(2).step_by(3).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    #[test]
    fn a_file_with_no_commit_isnt_in_head() {
        let repo = TestRepo::with_a_commit();
        repo.write("new.ts", "send()\n");
        let asked = ["README.md", "new.ts", "two\nlines"].map(str::to_string);
        let asked = BTreeSet::from(asked);
        let found = files_in(&test_repo::git(), repo.path(), "HEAD", &asked).unwrap();
        assert_eq!(found, BTreeSet::from(["README.md".to_string()]));
    }

    #[test]
    fn reads_a_file_as_it_was_in_a_commit() {
        let repo = TestRepo::with_a_commit();
        repo.write("README.md", "# changed\n");
        let git = test_repo::git();
        assert_eq!(size(&git, repo.path(), "HEAD", "README.md").unwrap(), 6);
        let content = content(&git, repo.path(), "HEAD", "README.md").unwrap();
        assert_eq!(content, b"# api\n");
    }

    #[test]
    fn reads_the_texts_of_a_commit_within_its_limits() {
        let repo = TestRepo::new();
        repo.write("a file.rs", "fn a() {}\n");
        repo.write("empty.rs", "");
        repo.write("large.rs", "x".repeat(60));
        repo.write("second.rs", "y".repeat(45));
        repo.write("folder/b.rs", "fn b() {}\n");
        repo.commit("First");
        repo.write("a file.rs", "changed\n");
        let paths = [
            "a file.rs",
            "empty.rs",
            "folder",
            "gone.rs",
            "large.rs",
            "second.rs",
            "folder/b.rs",
        ];
        let limits = TextLimits {
            file: 50,
            total: 60,
        };
        let texts = texts(&test_repo::git(), repo.path(), "HEAD", &paths, limits).unwrap();
        assert_eq!(
            texts.keys().collect::<Vec<_>>(),
            ["a file.rs", "empty.rs", "second.rs"]
        );
        assert_eq!(texts["a file.rs"], b"fn a() {}\n");
        assert_eq!(texts["empty.rs"], b"");
    }

    #[test]
    fn finds_a_filter_on_any_of_the_paths() {
        let repo = TestRepo::with_a_commit();
        repo.write(".gitattributes", "*.psd filter=lfs\n*.txt -filter\n");
        let has = |paths: &[&str]| has_filter(&test_repo::git(), repo.path(), paths).unwrap();
        assert!(has(&["a.txt", "two\nlines.psd"]));
        assert!(!has(&["a.txt", "README.md"]));
    }

    #[test]
    fn finds_the_filters_a_commit_has() {
        let repo = TestRepo::with_a_commit();
        repo.write(".gitattributes", "*.psd filter=lfs\n");
        repo.commit("Large files");
        repo.write(".gitattributes", "*.txt filter=lfs\n");
        let has = |commit: &str, path: &str| {
            has_filter_in(&test_repo::git(), repo.path(), commit, &[path]).unwrap()
        };
        assert!(has("HEAD", "a.psd"));
        assert!(!has("HEAD", "a.txt"));
        assert!(!has("HEAD~1", "a.psd"));
        assert_eq!(repo.git(&["status", "--porcelain"]), "M .gitattributes");
    }
}
