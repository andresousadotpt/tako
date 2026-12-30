use std::fs::{self, DirBuilder, File};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::git::{Git, GitError, LOCAL_LIMIT};
use crate::layout::FOLDER_MODE;
use crate::sessions::ok_if_missing;

const NO_BYTE_CHANGES: &str = "* -text -eol -ident -filter -working-tree-encoding\n";
const SETTINGS: &str = "\
[core]
\thooksPath = /dev/null
\tprecomposeUnicode = false
\tprotectHFS = false
\tprotectNTFS = false
[gc]
\tauto = 0
[user]
\tname = tako
\temail = tako@localhost
";
const INDEX: &str = "index";
const AT_THE_BASE: &str = "info/tako-base";
const BEFORE_THE_UNDO: &str = "info/tako-before-undo";
const YOURS: &str = "info/tako-yours";
const MESSAGE: &str = "Save";

#[derive(Debug)]
pub struct Store {
    path: PathBuf,
    git: Git,
    git_with_no_store: Git,
}

impl Store {
    pub fn new(git: &Git, path: PathBuf, folder: &Path) -> Store {
        let git_with_no_store = git.clone().with_no_settings();
        Store {
            git: git_with_no_store.clone().with_store(&path, folder),
            git_with_no_store,
            path,
        }
    }

    pub fn git(&self) -> &Git {
        &self.git
    }

    pub fn objects(&self) -> PathBuf {
        self.path.join("objects")
    }

    pub fn make_if_missing(&self) -> Result<(), GitError> {
        if self.path.is_dir() {
            return Ok(());
        }
        let half_made = self.half_made_folder().map_err(GitError::Files)?;
        let init = ["init", "--quiet", "--bare", "--template="];
        self.git_with_no_store.read(half_made.path(), &init)?;
        set_up(half_made.path())
            .and_then(|()| fs::rename(half_made.path(), &self.path))
            .map_err(GitError::Files)
    }

    fn half_made_folder(&self) -> io::Result<tempfile::TempDir> {
        let parent = self.path.parent().unwrap_or(&self.path);
        DirBuilder::new()
            .recursive(true)
            .mode(FOLDER_MODE)
            .create(parent)?;
        tempfile::Builder::new().prefix("new-").tempdir_in(parent)
    }

    pub fn remove(&self) -> Result<(), GitError> {
        ok_if_missing(fs::remove_dir_all(&self.path)).map_err(GitError::Files)
    }

    pub fn unlock(&self) -> Result<(), GitError> {
        ok_if_missing(fs::remove_file(self.path.join("index.lock"))).map_err(GitError::Files)
    }

    pub fn is_broken(&self) -> bool {
        let check = ["fsck", "--connectivity-only", "--no-dangling"];
        matches!(
            self.git.read(&self.path, &check),
            Err(GitError::Failed { .. })
        )
    }

    pub fn has(&self, commit: &str) -> bool {
        let look = ["cat-file", "-e", &format!("{commit}^{{commit}}")];
        !matches!(
            self.git.read(&self.path, &look),
            Err(GitError::Failed { .. })
        )
    }

    pub fn copy_index_to(&self, place: &Path) -> Result<(), GitError> {
        ok_if_missing(fs::copy(self.path.join(INDEX), place).map(drop)).map_err(GitError::Files)
    }

    pub fn at_the_base(&self) -> PathBuf {
        self.path.join(AT_THE_BASE)
    }

    pub fn before_the_undo(&self) -> PathBuf {
        self.path.join(BEFORE_THE_UNDO)
    }

    pub fn yours(&self) -> PathBuf {
        self.path.join(YOURS)
    }

    pub fn last_save(&self) -> Result<Option<String>, GitError> {
        let last = ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"];
        let lines = self.git.read_lines(&self.path, &last)?;
        Ok(lines.and_then(|lines| lines.into_iter().next()))
    }

    pub fn commit_index(&self, last: Option<&str>) -> Result<String, GitError> {
        let tree = self.git.read_line(&self.path, &["write-tree"])?;
        let mut new = vec!["commit-tree", &tree, "-m", MESSAGE];
        if let Some(last) = last {
            if self.tree_of(last)? == tree {
                return Ok(last.to_string());
            }
            new.extend(["-p", last]);
        }
        let commit = self.git.read_line(&self.path, &new)?;
        let move_head = ["update-ref", "HEAD", &commit];
        self.git.write(&self.path, &move_head, LOCAL_LIMIT)?;
        Ok(commit)
    }

    fn tree_of(&self, commit: &str) -> Result<String, GitError> {
        let tree = format!("{commit}^{{tree}}");
        self.git.read_line(&self.path, &["rev-parse", &tree])
    }
}

fn set_up(store: &Path) -> io::Result<()> {
    fs::set_permissions(store, fs::Permissions::from_mode(FOLDER_MODE))?;
    fs::create_dir_all(store.join("info"))?;
    fs::write(store.join("info/attributes"), NO_BYTE_CHANGES)?;
    let mut settings = File::options().append(true).open(store.join("config"))?;
    settings.write_all(SETTINGS.as_bytes())
}
