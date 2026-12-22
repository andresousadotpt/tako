use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::signed_apps::{copy, run};

pub const APP: &str = "tako-app";
const COPY_BUILD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/copy-build.sh");

pub struct DevelopmentBuild {
    folder: tempfile::TempDir,
    home: PathBuf,
}

impl DevelopmentBuild {
    pub fn new(home: &Path) -> DevelopmentBuild {
        DevelopmentBuild {
            folder: tempfile::tempdir().expect("can't make a build folder"),
            home: home.to_path_buf(),
        }
    }

    pub fn with_app(home: &Path, app: &str) -> DevelopmentBuild {
        let build = DevelopmentBuild::new(home);
        build.add(APP, Path::new(app));
        build
    }

    pub fn add(&self, name: &str, program: &Path) -> PathBuf {
        let path = self.folder.path().join(name);
        copy(program, &path);
        path
    }

    pub fn copy(&self, programs: &[&str]) -> PathBuf {
        let copy = run(Command::new(COPY_BUILD)
            .arg(self.folder.path())
            .args(programs)
            .env("HOME", &self.home));
        PathBuf::from(copy.trim_end())
    }

    pub fn copy_app(&self) -> PathBuf {
        self.copy(&[APP]).join(APP)
    }
}

pub fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("can't read the folder")
        .map(|entry| entry.expect("can't read an entry").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}
