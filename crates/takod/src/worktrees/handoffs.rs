use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;

use tako_platform::files::{Access, Folder};

use crate::arms::temp;
use crate::story::file::MAX_BYTES;

pub const STORY_FILE: &str = ".tako/handoffs/story.yaml";

pub const CHANGES_FILE: &str = ".tako/handoffs/changes.diff";

pub const CHANGES_FILE_NAME: &str = "changes.diff";
const FOLDERS: [&str; 2] = [".tako", "handoffs"];
pub const INSIDE_THE_FOLDER: &str = ".tako/handoffs/";
const GITIGNORE: &str = ".gitignore";
const STORY_FILE_NAME: &str = "story.yaml";
const WHOLE_HANDOFF: &str = "handoff.md";
const EVERY_FILE: &[u8] = b"*\n";

pub fn keep_out_of_git(worktree: &Path) -> io::Result<()> {
    let handoffs = open_or_create_all(worktree)?;
    match handoffs.create_file(OsStr::new(GITIGNORE)) {
        Ok(mut gitignore) => gitignore.write_all(EVERY_FILE),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error),
    }
}

pub fn save(worktree: &Path, arm: &str, text: &str) -> io::Result<String> {
    let handoffs = open_or_create_all(worktree)?;
    let mut numbered = (1_u32..).map(|number| format!("{arm}-{number}.md"));
    loop {
        let name = numbered.next().unwrap_or_default();
        match handoffs.create_file(OsStr::new(&name)) {
            Ok(mut file) => {
                file.write_all(text.as_bytes())?;
                return Ok(format!("{INSIDE_THE_FOLDER}{name}"));
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

pub fn save_changes(worktree: &Path, name: &str, diff: &str) -> io::Result<()> {
    let handoffs = open_or_create_all(worktree)?;
    let name = OsStr::new(name);
    match handoffs.remove(name) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    handoffs.create_file(name)?.write_all(diff.as_bytes())
}

pub fn save_changes_in_temp(folder: &Path, diff: &str) -> io::Result<String> {
    temp::create(folder)?;
    let file = folder.join(CHANGES_FILE_NAME);
    fs::write(&file, diff)?;
    Ok(file.display().to_string())
}

pub fn save_in_temp(folder: &Path, text: &str) -> io::Result<String> {
    let file = folder.join(WHOLE_HANDOFF);
    fs::write(&file, text)?;
    Ok(file.display().to_string())
}

pub fn read_story_file(worktree: &Path) -> io::Result<Option<Vec<u8>>> {
    match open_story_file(worktree) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn open_story_file(worktree: &Path) -> io::Result<Vec<u8>> {
    let mut folder = open_worktree(worktree)?;
    for name in FOLDERS {
        folder = folder.open_folder(OsStr::new(name))?;
    }
    let file = folder.open_file(OsStr::new(STORY_FILE_NAME), Access::Read)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("it isn't a file"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn is_handoff(path: &str) -> bool {
    path.starts_with(INSIDE_THE_FOLDER)
}

fn open_or_create_all(worktree: &Path) -> io::Result<Folder> {
    let mut folder = open_worktree(worktree)?;
    for name in FOLDERS {
        folder = open_or_create(&folder, OsStr::new(name))?;
    }
    Ok(folder)
}

fn open_worktree(worktree: &Path) -> io::Result<Folder> {
    let (Some(parent), Some(name)) = (worktree.parent(), worktree.file_name()) else {
        return Err(io::Error::from(ErrorKind::InvalidInput));
    };
    Folder::open(&fs::canonicalize(parent)?)?.open_folder(name)
}

fn open_or_create(parent: &Folder, name: &OsStr) -> io::Result<Folder> {
    match parent.create_folder(name) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => Err(error),
        _ => parent.open_folder(name),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::git::test_repo::TestRepo;
    use crate::worktrees::test_worktree::TestWorktree;

    const FILE: &str = ".tako/handoffs/.gitignore";

    struct Outside {
        folder: tempfile::TempDir,
    }

    impl Outside {
        fn new() -> Outside {
            Outside {
                folder: tempfile::tempdir().unwrap(),
            }
        }

        fn path(&self) -> &Path {
            self.folder.path()
        }

        fn is_empty(&self) -> bool {
            fs::read_dir(self.path()).unwrap().next().is_none()
        }
    }

    fn worktree_of_a_repo_with_a_link(at: &str, target: &Path) -> TestWorktree {
        let repo = TestRepo::with_a_commit();
        let link = repo.path().join(at);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(target, link).unwrap();
        repo.commit("Add a link");
        TestWorktree::of(repo)
    }

    #[test]
    fn a_new_worktree_keeps_its_handoff_files_out_of_git() {
        let setup = TestWorktree::new();
        assert_eq!(fs::read(setup.path().join(FILE)).unwrap(), EVERY_FILE);
        setup.write(".tako/handoffs/story.yaml", "main: [README.md]\n");
        setup.write(".tako/handoffs/writer/1.md", "## Summary\n");
        assert_eq!(setup.git(&["status", "--porcelain"]), "");
        setup.write(".tako/permissions.yaml", "allow: []\n");
        assert_eq!(setup.git(&["status", "--porcelain"]), "?? .tako/");
    }

    #[test]
    fn a_repo_that_ignores_the_folder_itself_works_too() {
        let repo = TestRepo::with_a_commit();
        repo.write(".gitignore", ".tako/\n");
        repo.commit("Ignore tako's folder");
        let setup = TestWorktree::of(repo);
        assert!(setup.path().join(FILE).is_file());
        assert_eq!(setup.git(&["status", "--porcelain"]), "");
    }

    #[test]
    fn a_gitignore_the_repo_has_there_stays() {
        let repo = TestRepo::with_a_commit();
        repo.write(FILE, "*.md\n");
        repo.commit("Add a handoff folder");
        let setup = TestWorktree::of(repo);
        assert_eq!(
            fs::read_to_string(setup.path().join(FILE)).unwrap(),
            "*.md\n"
        );
        assert_eq!(setup.git(&["status", "--porcelain"]), "");
    }

    #[test]
    fn handoff_files_are_written_only_inside_the_worktree() {
        for at in [".tako", ".tako/handoffs"] {
            let outside = Outside::new();
            let setup = worktree_of_a_repo_with_a_link(at, outside.path());
            assert!(keep_out_of_git(setup.path()).is_err(), "{at}");
            assert!(outside.is_empty(), "{at}");
        }
        let outside = Outside::new();
        let setup = worktree_of_a_repo_with_a_link(FILE, &outside.path().join("made"));
        keep_out_of_git(setup.path()).unwrap();
        assert!(outside.is_empty());
    }

    #[test]
    fn a_worktree_starts_when_its_handoff_folder_cant_be_made() {
        let repo = TestRepo::with_a_commit();
        repo.write(".tako", "a file\n");
        repo.commit("Add a file");
        let setup = TestWorktree::of(repo);
        assert!(setup.path().join("README.md").is_file());
        assert!(keep_out_of_git(setup.path()).is_err());
    }

    #[test]
    fn the_worktree_itself_must_be_a_folder() {
        let setup = TestWorktree::new();
        let link = setup.home.path().join("link");
        symlink(setup.repo.path(), &link).unwrap();
        assert!(keep_out_of_git(&link).is_err());
        assert!(!setup.repo.path().join(".tako").exists());
        assert_eq!(setup.repo.git(&["status", "--porcelain"]), "");
    }

    #[test]
    fn only_paths_in_the_folder_are_handoff_files() {
        assert!(is_handoff(".tako/handoffs/story.yaml"));
        assert!(!is_handoff(".tako/handoffs.md"));
        assert!(!is_handoff("lib/.tako/handoffs/story.yaml"));
    }
}
