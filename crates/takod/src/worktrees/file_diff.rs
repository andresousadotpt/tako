use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use tako_protocol::diff::{FileDiff, NoText};
use tako_protocol::worktree::FileStatus;

use crate::diff::{Version, compare};
use crate::git::changes::Change;
use crate::git::{Git, GitError, objects};

pub const MAX_FILE_BYTES: u64 = 1_000_000;
const MAX_REPLY_BYTES: usize = 4 * 1024 * 1024;
const PLAIN_FILE: &str = "100644";
const NO_MODE: &str = "000000";

pub fn read(git: &Git, worktree: &Path, base: &str, change: &Change) -> Result<FileDiff, GitError> {
    Ok(match versions(git, worktree, base, change)? {
        Ok((old, new)) => diff(change, old.as_deref(), new.as_deref()),
        Err(reason) => without_text(reason),
    })
}

type Text = Option<String>;

fn versions(
    git: &Git,
    worktree: &Path,
    base: &str,
    change: &Change,
) -> Result<Result<(Text, Text), NoText>, GitError> {
    if change.is_submodule() || change.path.ends_with('/') {
        return Ok(Err(NoText::Submodule));
    }
    let old_path = change.old_path.as_deref().unwrap_or(&change.path);
    if objects::has_filter(git, worktree, &[old_path, &change.path])? {
        return Ok(Err(NoText::Filtered));
    }
    let old = match old_bytes(git, worktree, base, change, old_path)? {
        Ok(old) => old,
        Err(reason) => return Ok(Err(reason)),
    };
    let new = match new_bytes(&worktree.join(&change.path)).map_err(GitError::Files)? {
        Ok(new) => new,
        Err(reason) => return Ok(Err(reason)),
    };
    let is_binary = |bytes: &Option<Vec<u8>>| bytes.as_ref().is_some_and(|text| text.contains(&0));
    if is_binary(&old) || is_binary(&new) {
        return Ok(Err(NoText::Binary));
    }
    Ok(Ok((old.map(to_text), new.map(to_text))))
}

fn to_text(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).into_owned()
}

type Bytes = Result<Option<Vec<u8>>, NoText>;

fn old_bytes(
    git: &Git,
    worktree: &Path,
    base: &str,
    change: &Change,
    path: &str,
) -> Result<Bytes, GitError> {
    if change.status == FileStatus::Added {
        return Ok(Ok(None));
    }
    let size = match objects::size(git, worktree, base, path) {
        Err(GitError::Failed { .. }) if change.status == FileStatus::Conflicted => {
            return Ok(Ok(None));
        }
        size => size?,
    };
    if size > MAX_FILE_BYTES {
        return Ok(Err(NoText::TooBig));
    }
    Ok(Ok(Some(objects::content(git, worktree, base, path)?)))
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

fn diff(change: &Change, old: Option<&str>, new: Option<&str>) -> FileDiff {
    let old_path = change.old_path.as_deref().unwrap_or(&change.path);
    let compared = compare(
        old.map(|text| version(old_path, &change.modes.old, text)),
        new.map(|text| version(&change.path, &change.modes.new, text)),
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
    use crate::git::test_repo::{self, TestRepo};

    fn diff_of(repo: &TestRepo, path: &str) -> FileDiff {
        let git = test_repo::git();
        let reading = reading::read(&git, repo.path(), "HEAD").unwrap();
        let file = reading.files.get(path).expect("the file has no change");
        read(&git, repo.path(), "HEAD", &file.change).unwrap()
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
