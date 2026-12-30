use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path};

use tako_platform::files::{Folder, Mode};

use super::stop::Stop;
use crate::copies::Limits;
use crate::copies::tree::{Entry, Kind, Tree};
use crate::git::{Git, GitError, objects};

const GIT_FOLDER: &str = ".git";
const LONGEST_FILE_YOU_WRITE_IN: u64 = 1_000_000;
const BYTES_AT_ONCE: u64 = 32 * 1024 * 1024;
const FILE: Mode = 0o644;
const PROGRAM: Mode = 0o755;
const FOLDER: Mode = 0o755;

pub struct Commit<'a> {
    git: Git,
    folder: &'a Path,
    tree: Tree,
}

pub struct WithYourLine<'a> {
    pub path: &'a Path,
    pub text: &'a str,
}

impl<'a> Commit<'a> {
    pub fn open(git: &Git, folder: &'a Path, commit: &str) -> io::Result<Commit<'a>> {
        let git = git.clone().with_only_local_objects();
        let tree = Tree::read(&git, folder, commit).map_err(from_git)?;
        let limits = Limits::default();
        let sizes = tree.paths().filter_map(|path| tree.get(path));
        let bytes: u64 = sizes.map(|entry| entry.size).sum();
        if tree.paths().count() > limits.files || bytes > limits.bytes {
            return Err(io::Error::other("the commit holds too much"));
        }
        if !tree.paths().all(is_plain) {
            return Err(io::Error::other("the commit has a path outside its folder"));
        }
        Ok(Commit { git, folder, tree })
    }

    pub fn text(&self, path: &Path) -> io::Result<String> {
        let entry = self
            .tree
            .get(path)
            .filter(|entry| entry.kind != Kind::Link && entry.size <= LONGEST_FILE_YOU_WRITE_IN);
        let entry = entry.ok_or_else(|| io::Error::other("not a small file in the commit"))?;
        let ids = BTreeSet::from([entry.id.as_str()]);
        let mut blobs = objects::blobs(&self.git, self.folder, &ids).map_err(from_git)?;
        let bytes = blobs.remove(&entry.id).unwrap_or_default();
        String::from_utf8(bytes).map_err(io::Error::other)
    }

    pub fn copy_to(
        &self,
        into: &Path,
        yours: Option<&WithYourLine<'_>>,
        stop: &Stop,
    ) -> io::Result<()> {
        let paths: Vec<&Path> = self.tree.paths().collect();
        let mut left = paths.as_slice();
        while !left.is_empty() {
            if stop.is_asked() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let (now, later) = left.split_at(self.count_at_once(left));
            self.copy_some(now, into, yours)?;
            left = later;
        }
        Ok(())
    }

    fn count_at_once(&self, paths: &[&Path]) -> usize {
        let mut bytes = 0;
        let fit = paths.iter().take_while(|path| {
            bytes += self.tree.get(path).map_or(0, |entry| entry.size);
            bytes <= BYTES_AT_ONCE
        });
        fit.count().max(1)
    }

    fn copy_some(
        &self,
        paths: &[&Path],
        into: &Path,
        yours: Option<&WithYourLine<'_>>,
    ) -> io::Result<()> {
        let entries: Vec<(&Path, &Entry)> = paths
            .iter()
            .filter_map(|path| Some((*path, self.tree.get(path)?)))
            .collect();
        let ids: BTreeSet<&str> = entries.iter().map(|(_, entry)| entry.id.as_str()).collect();
        let blobs = objects::blobs(&self.git, self.folder, &ids).map_err(from_git)?;
        for (path, entry) in entries {
            let yours = yours.filter(|yours| yours.path == path);
            let bytes = match yours {
                Some(yours) => yours.text.as_bytes(),
                None => blobs.get(&entry.id).map_or(&[][..], Vec::as_slice),
            };
            write_new(into, path, entry.kind, bytes)?;
        }
        Ok(())
    }
}

fn is_plain(path: &Path) -> bool {
    let is_gits_own = |name: &OsStr| name.eq_ignore_ascii_case(GIT_FOLDER);
    path.components()
        .all(|part| matches!(part, Component::Normal(name) if !is_gits_own(name)))
        && path.file_name().is_some()
        && !path.as_os_str().as_bytes().ends_with(b"/")
}

fn write_new(into: &Path, path: &Path, kind: Kind, bytes: &[u8]) -> io::Result<()> {
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let folder = folder_in(into, path.parent().unwrap_or(Path::new("")))?;
    let mode = match kind {
        Kind::Link => return folder.create_link(name, Path::new(OsStr::from_bytes(bytes))),
        Kind::File => FILE,
        Kind::Program => PROGRAM,
    };
    io::Write::write_all(&mut folder.create_file_with(name, mode)?, bytes)
}

fn folder_in(into: &Path, path: &Path) -> io::Result<Folder> {
    let mut folder = Folder::open(into)?;
    for name in path {
        match folder.create_folder_with(name, FOLDER) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            _ => folder = folder.open_folder(name)?,
        }
    }
    Ok(folder)
}

fn from_git(error: GitError) -> io::Error {
    io::Error::other(error)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;

    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    fn copy(repo: &TestRepo, commit: &str, yours: Option<&WithYourLine<'_>>) -> tempfile::TempDir {
        let into = tempfile::tempdir().unwrap();
        let own = into.path().canonicalize().unwrap();
        let commit = Commit::open(&test_repo::git(), repo.path(), commit).unwrap();
        commit.copy_to(&own, yours, &Stop::never()).unwrap();
        into
    }

    #[test]
    fn a_copy_has_only_what_the_commit_has() {
        let repo = TestRepo::with_a_submodule("other");
        repo.write(".gitignore", ".env\n");
        repo.write("src/net.ts", "old\n");
        repo.write_program("run.sh", "#!/bin/sh\n");
        let commit = repo.commit("Add net.ts");
        repo.write(".env", "KEY=1\n");
        repo.write("src/net.ts", "new\n");
        repo.write("draft.ts", "draft\n");
        let copy = copy(&repo, &commit, None);
        let read = |path: &str| fs::read_to_string(copy.path().join(path)).unwrap();
        assert_eq!(read("src/net.ts"), "old\n");
        for path in [".git", ".env", "draft.ts", "other"] {
            assert!(!copy.path().join(path).exists(), "{path}");
        }
        let mode = |path: &str| {
            let found = fs::metadata(copy.path().join(path)).unwrap();
            found.permissions().mode() & 0o111
        };
        assert_ne!(mode("run.sh"), 0);
        assert_eq!(mode("src/net.ts"), 0);
    }

    #[test]
    fn a_repos_hooks_and_filters_dont_run() {
        let repo = TestRepo::with_a_commit();
        let ran = repo.path().join("ran");
        let steals = format!("touch '{}'; cat", ran.display());
        for (name, value) in [
            ("filter.steal.smudge", steals.as_str()),
            ("filter.steal.process", steals.as_str()),
            ("core.fsmonitor", steals.as_str()),
        ] {
            repo.git(&["config", name, value]);
        }
        repo.git(&["config", "filter.steal.required", "true"]);
        let hook = format!("#!/bin/sh\ntouch '{}'\n", ran.display());
        repo.write_program(".git/hooks/post-checkout", &hook);
        repo.write_program(".git/hooks/post-index-change", &hook);
        let blob = repo.git(&["hash-object", "-w", "--no-filters", "README.md"]);
        repo.write(".gitattributes", "* filter=steal\n");
        let attributes = repo.git(&["hash-object", "-w", "--no-filters", ".gitattributes"]);
        for (id, path) in [(blob, "README.md"), (attributes, ".gitattributes")] {
            let entry = format!("100644,{id},{path}");
            repo.git(&["update-index", "--add", "--cacheinfo", &entry]);
        }
        let _ = fs::remove_file(&ran);
        let tree = repo.git(&["write-tree"]);
        let commit = repo.git(&["commit-tree", &tree, "-m", "Filter"]);
        let _ = fs::remove_file(&ran);
        let copy = copy(&repo, &commit, None);
        assert_eq!(
            fs::read_to_string(copy.path().join("README.md")).unwrap(),
            "# api\n"
        );
        assert!(!ran.exists());
    }

    #[test]
    fn a_repo_whose_git_settings_an_arm_could_have_changed_isnt_copied() {
        let repo = TestRepo::with_a_commit();
        let commit = repo.git(&["rev-parse", "HEAD"]);
        let home = tempfile::tempdir().unwrap();
        let git = test_repo::git_in_home(home.path());
        git.arm_folders().add([repo.path()]).unwrap();
        assert!(Commit::open(&git, repo.path(), &commit).is_ok());
        repo.git(&["config", "filter.planted.smudge", "touch ran"]);
        let error = Commit::open(&git, repo.path(), &commit).err().unwrap();
        assert!(error.to_string().contains("filter.planted.smudge"));
    }

    #[test]
    fn a_worktree_with_no_recorded_git_folder_isnt_copied() {
        let repo = TestRepo::with_a_commit();
        let commit = repo.git(&["rev-parse", "HEAD"]);
        let home = tempfile::tempdir().unwrap();
        let worktree = home
            .path()
            .join("worktrees/github.com/acme/api/retry/writer-1");
        repo.git(&[
            "worktree",
            "add",
            "-q",
            "--detach",
            &worktree.to_string_lossy(),
        ]);
        let git = test_repo::git_in_home(home.path());
        let error = Commit::open(&git, &worktree, &commit).err().unwrap();
        assert!(error.to_string().contains("it has no record"), "{error}");
    }

    #[test]
    fn your_line_goes_only_in_its_own_file() {
        let repo = TestRepo::with_a_commit();
        repo.write("a.ts", "same\n");
        repo.write("b.ts", "same\n");
        let commit = repo.commit("Two equal files");
        let yours = WithYourLine {
            path: Path::new("a.ts"),
            text: "$(touch ran) `x` '\n",
        };
        let copy = copy(&repo, &commit, Some(&yours));
        let read = |path: &str| fs::read_to_string(copy.path().join(path)).unwrap();
        assert_eq!(read("a.ts"), yours.text);
        assert_eq!(read("b.ts"), "same\n");
    }

    #[test]
    fn a_link_is_no_file_to_write_in() {
        let repo = TestRepo::with_a_commit();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("net.ts"), "yours\n").unwrap();
        symlink(outside.path().join("net.ts"), repo.path().join("net.ts")).unwrap();
        symlink(outside.path(), repo.path().join("lib")).unwrap();
        let commit = repo.commit("Links");
        let git = test_repo::git();
        let commit = Commit::open(&git, repo.path(), &commit).unwrap();
        for path in ["net.ts", "lib/net.ts", "../net.ts", "/etc/hosts", "lib"] {
            assert!(commit.text(Path::new(path)).is_err(), "{path}");
        }
        assert!(commit.text(Path::new("README.md")).is_ok());
    }

    #[test]
    fn nothing_is_written_through_a_link() {
        let own = tempfile::tempdir().unwrap();
        let into = own.path().canonicalize().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("kept"), "yours").unwrap();
        symlink(outside.path(), into.join("lib")).unwrap();
        symlink(outside.path().join("kept"), into.join("file")).unwrap();
        for path in ["lib/net.ts", "file"] {
            assert!(write_new(&into, Path::new(path), Kind::File, b"steal").is_err());
        }
        assert!(!outside.path().join("net.ts").exists());
        let kept = fs::read_to_string(outside.path().join("kept")).unwrap();
        assert_eq!(kept, "yours");
    }

    #[test]
    fn a_path_out_of_the_folder_or_into_git_is_refused() {
        for path in [
            "../a",
            "/a",
            "a/../../b",
            ".git/config",
            "a/.GIT/hooks/x",
            "",
        ] {
            assert!(!is_plain(&PathBuf::from(path)), "{path}");
        }
        for path in ["a", "a/b.ts", ".github/x", ".gitignore"] {
            assert!(is_plain(&PathBuf::from(path)), "{path}");
        }
    }

    #[test]
    fn a_stop_ends_the_copy() {
        let repo = TestRepo::with_a_commit();
        let commit = repo.git(&["rev-parse", "HEAD"]);
        let git = test_repo::git();
        let commit = Commit::open(&git, repo.path(), &commit).unwrap();
        let into = tempfile::tempdir().unwrap();
        let own = into.path().canonicalize().unwrap();
        assert!(commit.copy_to(&own, None, &Stop::asked_already()).is_err());
        assert!(!own.join("README.md").exists());
    }
}
