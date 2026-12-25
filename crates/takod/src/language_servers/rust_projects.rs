use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use super::cargo_folder::folders_in;
use super::program_files::folders_above;
use super::reach::Reach;

pub const CARGO_TOML: &str = "Cargo.toml";
const GIT: &str = ".git";
const MANIFESTS: [&str; 3] = [CARGO_TOML, "rust-project.json", ".rust-project.json"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RustProjects {
    folder: PathBuf,
    top_folder: PathBuf,
    has_only_open_files: bool,
    open_files: Vec<PathBuf>,
    pub cargo: Vec<PathBuf>,
}

impl RustProjects {
    pub fn find(reach: &Reach, open_files: Vec<PathBuf>) -> io::Result<RustProjects> {
        let mut projects = RustProjects {
            folder: reach.folder.clone(),
            top_folder: reach.top_folder.clone(),
            has_only_open_files: reach.has_only_open_files(),
            open_files,
            cargo: Vec::new(),
        };
        projects.cargo = projects.cargo_now(&[])?;
        Ok(projects)
    }

    pub fn have_changed(&self, files_opened_later: &[PathBuf]) -> bool {
        let now = self.cargo_now(files_opened_later);
        now.is_ok_and(|now| now != self.cargo)
    }

    pub fn lack_the_one_of(&self, file: &Path) -> bool {
        !self.has_only_open_files
            && !self.cargo.iter().any(|project| file.starts_with(project))
            && self.top_project_of(file).is_some()
    }

    fn cargo_now(&self, files_opened_later: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
        if self.has_only_open_files {
            return Ok(Vec::new());
        }
        let mut projects = found_by_rust_analyzer(&self.folder, &self.top_folder)?;
        let deeper: BTreeSet<PathBuf> = self
            .open_files
            .iter()
            .chain(files_opened_later)
            .filter(|file| !projects.iter().any(|project| file.starts_with(project)))
            .filter_map(|file| self.top_project_of(file))
            .collect();
        projects.extend(deeper);
        Ok(projects)
    }

    fn top_project_of(&self, file: &Path) -> Option<PathBuf> {
        let inside = file.strip_prefix(&self.folder).ok()?;
        if inside.components().any(|part| part.as_os_str() == GIT) {
            return None;
        }
        folders_above(&self.folder, file)
            .filter(|folder| is_project(folder))
            .last()
            .map(Path::to_path_buf)
    }

    pub fn is_on_its_own(&self, file: &Path) -> bool {
        let is_rust = file.extension().is_some_and(|extension| extension == "rs");
        let has_a_manifest = || {
            folders_above(&self.top_folder, file)
                .any(|folder| MANIFESTS.iter().any(|name| folder.join(name).is_file()))
        };
        is_rust && (self.has_only_open_files || !has_a_manifest())
    }

    pub fn linked_with(&self, files_on_their_own: &[PathBuf]) -> Vec<PathBuf> {
        if files_on_their_own.is_empty() && self.rust_analyzer_finds_them() {
            return Vec::new();
        }
        self.cargo
            .iter()
            .map(|project| project.join(CARGO_TOML))
            .chain(files_on_their_own.iter().cloned())
            .collect()
    }

    fn rust_analyzer_finds_them(&self) -> bool {
        self.cargo.iter().all(|project| {
            self.folder.starts_with(project) || project.parent() == Some(&self.folder)
        })
    }
}

fn is_project(folder: &Path) -> bool {
    folder.join(CARGO_TOML).is_file()
}

fn found_by_rust_analyzer(folder: &Path, top_folder: &Path) -> io::Result<Vec<PathBuf>> {
    let here_or_above: Vec<PathBuf> = folder
        .ancestors()
        .take_while(|above| above.starts_with(top_folder))
        .filter(|above| is_project(above))
        .map(Path::to_path_buf)
        .collect();
    if !here_or_above.is_empty() {
        return Ok(here_or_above);
    }
    let mut inside = folders_in(folder)?;
    inside.retain(|folder| is_project(folder));
    inside.sort();
    Ok(inside)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    struct Folder {
        _folder: tempfile::TempDir,
        top: PathBuf,
    }

    fn folder_with(projects: &[&str]) -> Folder {
        let folder = tempfile::tempdir().unwrap();
        let top = fs::canonicalize(folder.path()).unwrap();
        for project in projects {
            fs::create_dir_all(top.join(project)).unwrap();
            fs::write(top.join(project).join(CARGO_TOML), "").unwrap();
        }
        Folder {
            _folder: folder,
            top,
        }
    }

    impl Folder {
        fn projects(&self, has_only_open_files: bool) -> RustProjects {
            let reach = Reach::in_a_test(&self.top, has_only_open_files.then(Vec::new));
            RustProjects::find(&reach, Vec::new()).unwrap()
        }

        fn projects_with(&self, open_file: &str) -> RustProjects {
            let reach = Reach::in_a_test(&self.top, None);
            RustProjects::find(&reach, vec![self.top.join(open_file)]).unwrap()
        }
    }

    #[test]
    fn cargo_projects_are_here_or_above_and_never_above_the_repo() {
        let repo = folder_with(&["", "app", "app/deep"]);
        let deep = repo.top.join("app/deep");
        let found = found_by_rust_analyzer(&deep, &repo.top).unwrap();
        assert_eq!(
            found,
            [deep.clone(), repo.top.join("app"), repo.top.clone()]
        );
        assert_eq!(found_by_rust_analyzer(&deep, &deep).unwrap(), [deep]);
    }

    #[test]
    fn with_no_project_here_the_folders_right_inside_count() {
        let repo = folder_with(&["server", "web/deep"]);
        symlink("/Users", repo.top.join("link")).unwrap();
        let found = found_by_rust_analyzer(&repo.top, &repo.top).unwrap();
        assert_eq!(found, [repo.top.join("server")]);
    }

    #[test]
    fn a_rust_file_with_no_project_above_it_is_on_its_own() {
        let folder = folder_with(&["server"]);
        let projects = folder.projects(false);
        let is_on_its_own = |file| projects.is_on_its_own(&folder.top.join(file));
        assert!(is_on_its_own("a.rs"));
        assert!(is_on_its_own("week-1/a.rs"));
        assert!(!is_on_its_own("server/src/main.rs"));
        assert!(!is_on_its_own("a.ts"));
        let one_project = folder_with(&[""]);
        let deep = one_project.top.join("server/a.rs");
        assert!(!one_project.projects(false).is_on_its_own(&deep));
    }

    #[test]
    fn every_rust_file_is_on_its_own_where_only_open_files_count() {
        let folder = folder_with(&["server"]);
        let projects = folder.projects(true);
        assert!(projects.is_on_its_own(&folder.top.join("server/src/main.rs")));
    }

    #[test]
    fn a_file_on_its_own_comes_after_the_projects() {
        let folder = folder_with(&["server"]);
        let file = folder.top.join("a.rs");
        let linked = folder
            .projects(false)
            .linked_with(std::slice::from_ref(&file));
        assert_eq!(linked, [folder.top.join("server/Cargo.toml"), file]);
    }

    #[test]
    fn an_open_file_adds_the_top_project_above_it() {
        let folder = folder_with(&["server", "week-1/api", "week-1/api/crates/core"]);
        let projects = folder.projects_with("week-1/api/crates/core/src/lib.rs");
        let found = [folder.top.join("server"), folder.top.join("week-1/api")];
        assert_eq!(projects.cargo, found);
        let linked = found.map(|project| project.join(CARGO_TOML));
        assert_eq!(projects.linked_with(&[]), linked);
    }

    #[test]
    fn projects_that_rust_analyzer_finds_are_not_linked() {
        let folder = folder_with(&["server", "week-1/api"]);
        let projects = folder.projects_with("server/src/main.rs");
        assert_eq!(projects.cargo, [folder.top.join("server")]);
        assert!(projects.linked_with(&[]).is_empty());
    }

    #[test]
    fn only_a_file_in_a_project_not_known_yet_needs_another_one() {
        let folder = folder_with(&["server", "week-1/api", ".git/deep/api"]);
        let projects = folder.projects(false);
        let lack_the_one_of = |file| projects.lack_the_one_of(&folder.top.join(file));
        assert!(lack_the_one_of("week-1/api/src/main.rs"));
        assert!(!lack_the_one_of("server/src/main.rs"));
        assert!(!lack_the_one_of("week-1/a.rs"));
        assert!(!lack_the_one_of(".git/deep/api/src/main.rs"));
        assert!(!projects.lack_the_one_of(Path::new("/elsewhere/src/lib.rs")));
        let only_open_files = folder.projects(true);
        assert!(!only_open_files.lack_the_one_of(&folder.top.join("week-1/api/a.rs")));
    }

    #[test]
    fn a_new_project_above_an_open_file_counts_as_a_change() {
        let folder = folder_with(&[]);
        let at_the_start = folder.projects_with("week-1/api/a.rs");
        let opened_later = [folder.top.join("week-1/api/b.rs")];
        let projects = folder.projects(false);
        assert!(!projects.have_changed(&opened_later));
        let project = folder.top.join("week-1/api");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join(CARGO_TOML), "").unwrap();
        assert!(at_the_start.have_changed(&[]));
        assert!(projects.have_changed(&opened_later));
        assert!(!projects.have_changed(&[]));
    }

    #[test]
    fn a_new_project_counts_as_a_change() {
        let folder = folder_with(&[]);
        let projects = folder.projects(false);
        assert!(!projects.have_changed(&[]));
        fs::write(folder.top.join(CARGO_TOML), "").unwrap();
        assert!(projects.have_changed(&[]));
        assert!(!folder_with(&[]).projects(true).have_changed(&[]));
    }
}
