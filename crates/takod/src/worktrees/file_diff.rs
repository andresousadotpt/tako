use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use tako_protocol::diff::{FileDiff, NoLines, NoText};
use tako_protocol::worktree::FileStatus;

use crate::diff::{Version, compare};
use crate::git::changes::Change;
use crate::git::{Git, GitError, objects};

pub const MAX_FILE_BYTES: u64 = 1_000_000;
const MAX_REPLY_BYTES: usize = 4 * 1024 * 1024;
const PLAIN_FILE: &str = "100644";
const NO_MODE: &str = "000000";

#[derive(Debug, Clone, Copy)]
pub enum NewSide<'a> {
    OnDisk,
    InCommit(&'a str),
}

type ReadContent = fn(&Git, &Path, &str, &str) -> Result<Vec<u8>, GitError>;

impl NewSide<'_> {
    fn how_to_read_a_commit(self) -> ReadContent {
        match self {
            NewSide::OnDisk => objects::content,
            NewSide::InCommit(_) => objects::content_as_committed,
        }
    }
}

pub fn read(
    git: &Git,
    folder: &Path,
    base: &str,
    new_side: NewSide,
    change: &Change,
) -> Result<FileDiff, GitError> {
    Ok(match versions(git, folder, base, new_side, change)? {
        Ok(versions) => FileDiff {
            no_lines: why_no_lines(git, folder, base, change, &versions)?,
            ..diff(change, &versions)
        },
        Err(reason) => without_text(reason),
    })
}

struct Versions {
    old: Option<Vec<u8>>,
    new: Option<Vec<u8>>,
}

fn why_no_lines(
    git: &Git,
    worktree: &Path,
    base: &str,
    change: &Change,
    versions: &Versions,
) -> Result<Option<NoLines>, GitError> {
    let (Some(old), Some(new)) = (&versions.old, &versions.new) else {
        return Ok(None);
    };
    if old != new {
        let look_the_same = to_text(old) == to_text(new);
        return Ok(look_the_same.then_some(NoLines::NotUtf8));
    }
    let git_counts_lines = change.added + change.removed > 0;
    if !git_counts_lines {
        return Ok(None);
    }
    let committed = objects::content_as_committed(git, worktree, base, change.path_in_the_base())?;
    let has_windows_line_ends = committed.windows(2).any(|pair| pair == b"\r\n");
    Ok(has_windows_line_ends.then_some(NoLines::LineEndings))
}

fn versions(
    git: &Git,
    folder: &Path,
    base: &str,
    new_side: NewSide,
    change: &Change,
) -> Result<Result<Versions, NoText>, GitError> {
    if change.is_submodule() || change.path.ends_with('/') {
        return Ok(Err(NoText::Submodule));
    }
    let old_path = change.path_in_the_base();
    let paths = [old_path, change.path.as_str()];
    let has_filter = match new_side {
        NewSide::OnDisk => objects::has_filter(git, folder, &paths)?,
        NewSide::InCommit(commit) => objects::has_filter_in(git, folder, commit, &paths)?,
    };
    if has_filter {
        return Ok(Err(NoText::Filtered));
    }
    let old = match old_bytes(git, folder, base, change, new_side.how_to_read_a_commit())? {
        Ok(old) => old,
        Err(reason) => return Ok(Err(reason)),
    };
    let new = match new_side {
        NewSide::OnDisk => new_bytes(&folder.join(&change.path)).map_err(GitError::Files)?,
        NewSide::InCommit(_) if change.status == FileStatus::Deleted => Ok(None),
        NewSide::InCommit(commit) => committed_bytes(git, folder, commit, &change.path)?,
    };
    let new = match new {
        Ok(new) => new,
        Err(reason) => return Ok(Err(reason)),
    };
    let is_binary = |bytes: &Option<Vec<u8>>| bytes.as_ref().is_some_and(|text| text.contains(&0));
    if is_binary(&old) || is_binary(&new) {
        return Ok(Err(NoText::Binary));
    }
    Ok(Ok(Versions { old, new }))
}

fn to_text(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes)
}

type Bytes = Result<Option<Vec<u8>>, NoText>;

fn old_bytes(
    git: &Git,
    worktree: &Path,
    base: &str,
    change: &Change,
    content: ReadContent,
) -> Result<Bytes, GitError> {
    let path = change.path_in_the_base();
    if change.status == FileStatus::Added {
        return Ok(Ok(None));
    }
    let size = match objects::size(git, worktree, base, path) {
        Err(GitError::Failed { .. }) if change.status == FileStatus::Conflicted => {
            return Ok(Ok(None));
        }
        size => size?,
    };
    text_of_size(size, || content(git, worktree, base, path))
}

fn committed_bytes(git: &Git, folder: &Path, commit: &str, path: &str) -> Result<Bytes, GitError> {
    let size = objects::size(git, folder, commit, path)?;
    text_of_size(size, || {
        objects::content_as_committed(git, folder, commit, path)
    })
}

fn text_of_size(
    size: u64,
    content: impl FnOnce() -> Result<Vec<u8>, GitError>,
) -> Result<Bytes, GitError> {
    if size > MAX_FILE_BYTES {
        return Ok(Err(NoText::TooBig));
    }
    content().map(|bytes| Ok(Some(bytes)))
}

fn new_bytes(path: &Path) -> io::Result<Bytes> {
    let metadata = match fs::symlink_metadata(path) {
        Err(error) if is_missing(&error) => return Ok(Ok(None)),
        metadata => metadata?,
    };
    if metadata.is_symlink() {
        let target = fs::read_link(path)?;
        return Ok(Ok(Some(target.as_os_str().as_bytes().to_vec())));
    }
    if metadata.is_dir() {
        return Ok(Ok(None));
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Ok(Err(NoText::TooBig));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Ok(Err(NoText::TooBig));
    }
    Ok(Ok(Some(bytes)))
}

fn is_missing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

fn diff(change: &Change, versions: &Versions) -> FileDiff {
    let old = versions.old.as_deref().map(to_text);
    let new = versions.new.as_deref().map(to_text);
    let old_path = change.path_in_the_base();
    let compared = compare(
        old.as_deref()
            .map(|text| version(old_path, &change.modes.old, text)),
        new.as_deref()
            .map(|text| version(&change.path, &change.modes.new, text)),
    );
    let diff = FileDiff {
        patch: compared.patch,
        words: compared.words,
        ..FileDiff::default()
    };
    let is_small = serde_json::to_vec(&diff).is_ok_and(|json| json.len() <= MAX_REPLY_BYTES);
    if is_small {
        diff
    } else {
        without_text(NoText::TooBig)
    }
}

fn version<'a>(path: &'a str, mode: &'a str, text: &'a str) -> Version<'a> {
    let mode = if mode.is_empty() || mode == NO_MODE {
        PLAIN_FILE
    } else {
        mode
    };
    Version { path, mode, text }
}

fn without_text(reason: NoText) -> FileDiff {
    FileDiff {
        no_text: Some(reason),
        ..FileDiff::default()
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::super::reading;
    use super::*;
    use crate::git::changes;
    use crate::git::test_repo::{self, TestRepo};

    fn diff_of(repo: &TestRepo, path: &str) -> FileDiff {
        let git = test_repo::git();
        let reading = reading::read(&git, repo.path(), "HEAD").unwrap();
        let file = reading.files.get(path).expect("the file has no change");
        read(&git, repo.path(), "HEAD", NewSide::OnDisk, &file.change).unwrap()
    }

    fn reason(repo: &TestRepo, path: &str) -> Option<NoText> {
        let diff = diff_of(repo, path);
        assert_eq!(diff.patch, "");
        diff.no_text
    }

    #[test]
    fn compares_the_file_with_the_base() {
        let repo = TestRepo::with_a_commit();
        repo.write("README.md", "# web\n");
        let diff = diff_of(&repo, "README.md");
        assert!(diff.patch.ends_with("@@ -1,1 +1,1 @@\n-# api\n+# web\n"));
        assert_eq!(diff.words.len(), 2);
        assert_eq!(diff.no_text, None);
    }

    #[test]
    fn a_change_between_commits_runs_no_filter_from_your_folder() {
        let repo = TestRepo::with_a_commit();
        repo.write("a.txt", "one\n");
        let base = repo.commit("Second");
        repo.write("a.txt", "two\n");
        let head = repo.commit("Third");
        repo.write(".gitattributes", "*.txt filter=mark\n");
        repo.git(&["config", "filter.mark.smudge", "touch filter-ran; cat"]);
        let git = test_repo::git();
        let changes = changes::between(&git, repo.path(), &base, &head).unwrap();
        let new_side = NewSide::InCommit(&head);
        let diff = read(&git, repo.path(), &base, new_side, &changes[0]).unwrap();
        assert!(diff.patch.ends_with("-one\n+two\n"));
        assert!(!repo.path().join("filter-ran").exists());
    }

    #[test]
    fn git_applies_the_patch() {
        let repo = TestRepo::new();
        repo.write("edited \"one\".txt", "1\n2\n3");
        repo.write("deleted.txt", "gone\n");
        repo.commit("First");
        repo.write("edited \"one\".txt", "1\ntwo\n3\n");
        std::fs::remove_file(repo.path().join("deleted.txt")).unwrap();
        repo.write("new\nfile.txt", "new\r\n");
        let names = ["deleted.txt", "edited \"one\".txt", "new\nfile.txt"];
        let patches: String = names.map(|name| diff_of(&repo, name).patch).concat();
        let patch = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(patch.path(), patches).unwrap();
        repo.git(&["add", "--all"]);
        let tree = repo.git(&["write-tree"]);
        repo.git(&["reset", "-q", "--hard"]);
        let patch = patch.path().to_string_lossy().into_owned();
        repo.git(&["apply", "--index", "--whitespace=nowarn", &patch]);
        assert_eq!(repo.git(&["write-tree"]), tree);
    }

    #[test]
    fn a_symlink_gives_its_target_and_not_the_file_behind_it() {
        let repo = TestRepo::with_a_commit();
        symlink("/etc/hosts", repo.path().join("link")).unwrap();
        let diff = diff_of(&repo, "link");
        assert!(diff.patch.contains("new file mode 120000\n"));
        assert!(
            diff.patch
                .ends_with("+/etc/hosts\n\\ No newline at end of file\n")
        );
    }

    #[test]
    fn line_ends_that_git_changes_on_checkout_are_no_change() {
        let repo = TestRepo::new();
        repo.write(".gitattributes", "*.txt text eol=crlf\n");
        repo.write("a.txt", "one\r\ntwo\r\n");
        repo.commit("First");
        repo.write("a.txt", "one\r\n2\r\n");
        let diff = diff_of(&repo, "a.txt");
        assert!(diff.patch.ends_with(" one\r\n-two\r\n+2\r\n"));
    }

    #[test]
    fn text_that_isnt_utf_8_says_so_only_when_no_line_shows() {
        let repo = TestRepo::new();
        repo.write("same.txt", b"caf\xe9\n");
        repo.write("other.txt", b"caf\xe9\none\n");
        repo.commit("First");
        repo.write("same.txt", b"caf\xe8\n");
        repo.write("other.txt", b"caf\xe8\ntwo\n");
        let same = diff_of(&repo, "same.txt");
        assert_eq!(same.no_lines, Some(NoLines::NotUtf8));
        assert_eq!(same.no_text, None);
        assert!(!same.patch.contains("@@"));
        let other = diff_of(&repo, "other.txt");
        assert_eq!(other.no_lines, None);
        assert!(other.patch.ends_with("-one\n+two\n"));
    }

    #[test]
    fn line_ends_that_only_git_sees_change_say_so() {
        let repo = TestRepo::new();
        repo.write("a.bat", "one\r\ntwo\r\n");
        repo.write("b.bat", "one\r\ntwo\r\n");
        repo.commit("First");
        repo.write(".gitattributes", "*.bat text\n");
        repo.write("a.bat", "one\r\ntwo\r\n");
        repo.write("b.bat", "one\r\n2\r\n");
        let only_line_ends = diff_of(&repo, "a.bat");
        assert_eq!(only_line_ends.no_lines, Some(NoLines::LineEndings));
        assert!(!only_line_ends.patch.contains("@@"));
        let a_line_too = diff_of(&repo, "b.bat");
        assert_eq!(a_line_too.no_lines, None);
        assert!(a_line_too.patch.ends_with("-two\r\n+2\r\n"));
    }

    #[test]
    fn a_new_name_or_mode_has_no_other_reason() {
        let repo = TestRepo::with_a_commit();
        std::fs::rename(repo.path().join("README.md"), repo.path().join("GUIDE.md")).unwrap();
        repo.git(&["add", "--all"]);
        let renamed = diff_of(&repo, "GUIDE.md");
        assert!(renamed.patch.contains("rename from README.md\n"));
        assert_eq!((renamed.no_text, renamed.no_lines), (None, None));
        repo.write("empty.txt", "");
        assert_eq!(diff_of(&repo, "empty.txt").no_lines, None);
    }

    #[test]
    fn a_conflict_shows_its_marks_against_the_base() {
        let repo = TestRepo::with_a_conflict_in("README.md");
        let diff = diff_of(&repo, "README.md");
        let first_mark = format!("+{} HEAD\n ours\n", "<".repeat(7));
        assert!(diff.patch.contains(&first_mark));
    }

    #[test]
    fn says_why_a_file_has_no_text() {
        let repo = TestRepo::with_a_submodule("mod");
        repo.write("mod/README.md", "# changed\n");
        repo.write("image.bin", b"\0one");
        repo.write("big.txt", "a".repeat(1_000_001));
        repo.write(".gitattributes", "*.psd filter=lfs\n");
        repo.write("a.psd", "design\n");
        repo.write("inner/README.md", "# inner\n");
        test_repo::git_in(&repo.path().join("inner"), &["init", "-q"]);
        assert_eq!(reason(&repo, "mod"), Some(NoText::Submodule));
        assert_eq!(reason(&repo, "inner/"), Some(NoText::Submodule));
        assert_eq!(reason(&repo, "image.bin"), Some(NoText::Binary));
        assert_eq!(reason(&repo, "big.txt"), Some(NoText::TooBig));
        assert_eq!(reason(&repo, "a.psd"), Some(NoText::Filtered));
    }

    #[test]
    fn a_reply_that_is_too_long_has_no_text() {
        let repo = TestRepo::with_a_commit();
        repo.write("a.txt", "\u{1}".repeat(900_000));
        assert_eq!(reason(&repo, "a.txt"), Some(NoText::TooBig));
    }
}
