use std::io;
use std::path::{Path, PathBuf};

use super::cargo_folder::folders_in;
use super::program_files::folders_above;
use super::reach::Reach;

pub const CARGO_TOML: &str = "Cargo.toml";
const MANIFESTS: [&str; 3] = [CARGO_TOML, "rust-project.json", ".rust-project.json"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RustProjects {
    folder: PathBuf,
    top_folder: PathBuf,
    has_only_open_files: bool,
    pub cargo: Vec<PathBuf>,
}

impl RustProjects {
    pub fn find(reach: &Reach) -> io::Result<RustProjects> {
        let has_only_open_files = reach.has_only_open_files();
        Ok(RustProjects {
            cargo: if has_only_open_files {
                Vec::new()
            } else {
                cargo_projects(&reach.folder, &reach.top_folder)?
            },
            folder: reach.folder.clone(),
            top_folder: reach.top_folder.clone(),
            has_only_open_files,
        })
    }

    pub fn have_changed(&self) -> bool {
        let now = cargo_projects(&self.folder, &self.top_folder);
        !self.has_only_open_files && now.is_ok_and(|now| now != self.cargo)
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
        self.cargo
            .iter()
            .map(|project| project.join(CARGO_TOML))
            .chain(files_on_their_own.iter().cloned())
            .collect()
    }
}

fn cargo_projects(folder: &Path, top_folder: &Path) -> io::Result<Vec<PathBuf>> {
    let is_project = |folder: &PathBuf| folder.join(CARGO_TOML).is_file();
    let here_or_above: Vec<PathBuf> = folder
        .ancestors()
        .take_while(|above| above.starts_with(top_folder))
        .map(Path::to_path_buf)
        .filter(is_project)
        .collect();
    if !here_or_above.is_empty() {
        return Ok(here_or_above);
    }
    let mut inside: Vec<PathBuf> = folders_in(folder)?.into_iter().filter(is_project).collect();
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
            RustProjects {
                folder: self.top.clone(),
                top_folder: self.top.clone(),
                has_only_open_files,
                cargo: cargo_projects(&self.top, &self.top).unwrap(),
            }
        }
    }

    #[test]
    fn cargo_projects_are_here_or_above_and_never_above_the_repo() {
        let repo = folder_with(&["", "app", "app/deep"]);
        let deep = repo.top.join("app/deep");
        let found = cargo_projects(&deep, &repo.top).unwrap();
        assert_eq!(
            found,
            [deep.clone(), repo.top.join("app"), repo.top.clone()]
        );
        assert_eq!(cargo_projects(&deep, &deep).unwrap(), [deep]);
    }

    #[test]
    fn with_no_project_here_the_folders_right_inside_count() {
        let repo = folder_with(&["server", "web/deep"]);
        symlink("/Users", repo.top.join("link")).unwrap();
        let found = cargo_projects(&repo.top, &repo.top).unwrap();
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
    fn a_new_project_counts_as_a_change() {
        let folder = folder_with(&[]);
        let projects = folder.projects(false);
        assert!(!projects.have_changed());
        fs::write(folder.top.join(CARGO_TOML), "").unwrap();
        assert!(projects.have_changed());
        assert!(!folder_with(&[]).projects(true).have_changed());
    }
}
