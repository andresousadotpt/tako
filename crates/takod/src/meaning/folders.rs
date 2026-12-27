use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    library: Vec<PathBuf>,
    by_meaning: Vec<PathBuf>,
}

impl Folders {
    pub fn new(library: &[PathBuf], by_meaning: &[PathBuf]) -> Folders {
        let library: Vec<PathBuf> = library.iter().map(|path| real(path)).collect();
        let by_meaning = by_meaning
            .iter()
            .map(|path| real(path))
            .filter(|path| library.contains(path))
            .collect();
        Folders {
            library,
            by_meaning,
        }
    }

    pub fn library(&self) -> &[PathBuf] {
        &self.library
    }

    pub fn by_meaning(&self) -> &[PathBuf] {
        &self.by_meaning
    }

    pub fn reads(&self, root: &Path) -> bool {
        self.by_meaning.iter().any(|folder| folder == root)
    }
}

fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_folder_of_the_library_is_read_by_meaning() {
        let paths = |paths: &[&str]| paths.iter().map(PathBuf::from).collect::<Vec<_>>();
        let folders = Folders::new(
            &paths(&["/nowhere/api", "/nowhere/specs"]),
            &paths(&["/nowhere/specs", "/nowhere/unlinked"]),
        );
        assert_eq!(folders.by_meaning(), paths(&["/nowhere/specs"]));
        assert!(folders.reads(Path::new("/nowhere/specs")));
        assert!(!folders.reads(Path::new("/nowhere/api")));
    }
}
