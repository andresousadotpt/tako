use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use super::{Git, GitError, fields};

const FACTS: [&str; 9] = [
    "rev-parse",
    "--path-format=absolute",
    "--show-object-format",
    "--git-path",
    "index",
    "--git-path",
    "objects",
    "--git-path",
    "info/exclude",
];
const HEAD_COMMIT: [&str; 4] = ["rev-parse", "--verify", "--quiet", "HEAD"];

pub struct InsideSubmodule {
    git: Git,
    _own_git_folder: tempfile::TempDir,
}

struct Facts {
    object_format: String,
    index: PathBuf,
    objects: PathBuf,
    exclude: PathBuf,
}

impl InsideSubmodule {
    pub fn of(git: &Git, submodule: &Path) -> Result<InsideSubmodule, GitError> {
        let git = git.for_a_submodule();
        let facts = Facts::read(&git, submodule)?;
        let head = git.read_lines(submodule, &HEAD_COMMIT)?;
        let own = tempfile::tempdir().map_err(GitError::Files)?;
        let format = format!("--object-format={}", facts.object_format);
        let init = ["init", "--quiet", "--bare", "--template=", &format];
        git.clone().with_no_settings().read(own.path(), &init)?;
        if let Some(head) = head.as_deref().and_then(<[String]>::first) {
            fs::write(own.path().join("HEAD"), format!("{head}\n")).map_err(GitError::Files)?;
        }
        link_exclude(own.path(), &facts.exclude).map_err(GitError::Files)?;
        Ok(InsideSubmodule {
            git: git
                .with_store(own.path(), submodule)
                .with_objects(&own.path().join("objects"), &facts.objects)
                .with_index(&facts.index),
            _own_git_folder: own,
        })
    }

    pub fn git(&self) -> &Git {
        &self.git
    }
}

impl Facts {
    fn read(git: &Git, submodule: &Path) -> Result<Facts, GitError> {
        let printed = git.read_line(submodule, &FACTS)?;
        let lines: Vec<&str> = printed.lines().collect();
        let [object_format, index, objects, exclude] = lines.as_slice() else {
            return Err(fields::unreadable(&FACTS));
        };
        Ok(Facts {
            object_format: (*object_format).to_string(),
            index: index.into(),
            objects: objects.into(),
            exclude: exclude.into(),
        })
    }
}

fn link_exclude(own: &Path, exclude: &Path) -> io::Result<()> {
    let info = own.join("info");
    fs::create_dir_all(&info)?;
    symlink(exclude, info.join("exclude"))
}
