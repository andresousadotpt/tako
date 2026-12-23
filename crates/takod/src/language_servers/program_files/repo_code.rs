use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::named::Named;
use super::paths::{real_place, without_dots};

const ANY_MAY_RUN: u32 = 0o111;

pub fn is_repo_code(named: &Named, real_folders: &[PathBuf]) -> bool {
    match named {
        Named::Program(path) => is_in(path, real_folders),
        Named::MaybeProgram(path) => is_a_program(path) && is_in(path, real_folders),
        Named::Unclear(_) => true,
    }
}

fn is_in(path: &Path, real_folders: &[PathBuf]) -> bool {
    let is_inside = |real: &Path| real_folders.iter().any(|folder| real.starts_with(folder));
    let goes_through_one = without_dots(path)
        .ancestors()
        .filter_map(|above| fs::canonicalize(above).ok())
        .any(|real| is_inside(&real));
    goes_through_one || real_place(path).is_none_or(|real| is_inside(&real))
}

fn is_a_program(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| {
        metadata.is_file() && metadata.permissions().mode() & ANY_MAY_RUN != 0
    })
}

#[cfg(test)]
mod tests {
    use std::fs::Permissions;
    use std::os::unix::fs::symlink;

    use super::*;

    struct Setup {
        _folder: tempfile::TempDir,
        root: PathBuf,
    }

    fn setup() -> Setup {
        let folder = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(folder.path()).unwrap();
        for path in ["api/tools/run", "outside/run"] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "").unwrap();
            fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
        }
        fs::write(root.join("api/tools/notes"), "").unwrap();
        Setup {
            _folder: folder,
            root,
        }
    }

    impl Setup {
        fn is_repo_code(&self, named: impl Fn(PathBuf) -> Named, path: &str) -> bool {
            is_repo_code(&named(self.root.join(path)), &[self.root.join("api")])
        }

        fn link(&self, path: &str, target: &str) {
            symlink(target, self.root.join(path)).unwrap();
        }
    }

    #[test]
    fn a_program_from_the_repo_is_repo_code_even_before_its_there() {
        let setup = setup();
        for path in ["api/tools/run", "api/gone/run", "outside/../api/tools/run"] {
            assert!(setup.is_repo_code(Named::Program, path), "{path}");
        }
        for path in ["outside/run", "outside/gone", "api/../outside/run"] {
            assert!(!setup.is_repo_code(Named::Program, path), "{path}");
        }
    }

    #[test]
    fn links_are_followed_both_ways() {
        let setup = setup();
        setup.link("outside/to-the-repo", "../api/tools/run");
        setup.link("outside/folder", "../api/tools");
        setup.link("outside/broken", "gone");
        setup.link("api/leaves", "../outside/run");
        setup.link("same", "api");
        for path in [
            "outside/to-the-repo",
            "outside/folder/run",
            "outside/broken",
            "api/leaves",
            "same/leaves",
        ] {
            assert!(setup.is_repo_code(Named::Program, path), "{path}");
        }
    }

    #[test]
    fn a_path_that_may_be_a_program_counts_only_when_it_can_run() {
        let setup = setup();
        assert!(setup.is_repo_code(Named::MaybeProgram, "api/tools/run"));
        for path in ["api/tools/notes", "api/tools", "api/gone", "outside/run"] {
            assert!(!setup.is_repo_code(Named::MaybeProgram, path), "{path}");
        }
    }

    #[test]
    fn a_program_tako_cant_follow_is_repo_code() {
        assert!(is_repo_code(&Named::Unclear("sh run".to_string()), &[]));
    }
}
