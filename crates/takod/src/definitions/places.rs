use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use tako_protocol::definition::DefinitionPlace;
use tako_protocol::repo_or_folder::RepoOrFolder;

use super::arm::ARMS;
use super::folder::{DefinitionFile, Kind};
use super::loop_file::{LOOPS, Loop};
use super::{repo_files, shipped_arms, your_files};
use crate::file_methods::error_at;

pub type Folder = (PathBuf, RepoOrFolder);

#[derive(Debug)]
pub struct Places<T> {
    pub yours: Vec<DefinitionFile<T>>,
    pub repos: Vec<RepoFiles<T>>,
}

#[derive(Debug)]
pub struct RepoFiles<T> {
    pub folder: PathBuf,
    pub files: Vec<DefinitionFile<T>>,
}

impl<T> Places<T> {
    pub fn read(home: &Path, folders: &[Folder], kind: &Kind<T>) -> Places<T> {
        let repos = folders.iter().map(|(folder, own)| RepoFiles {
            folder: folder.clone(),
            files: repo_files(folder, *own, kind),
        });
        Places {
            yours: your_files(home, kind),
            repos: repos.collect(),
        }
    }

    pub fn listed(self) -> impl Iterator<Item = (DefinitionPlace, DefinitionFile<T>)> {
        let yours = self.yours.into_iter().map(|file| {
            let path = file.path.clone();
            (DefinitionPlace::Yours { path }, file)
        });
        let repos = self.repos.into_iter().flat_map(|repo| {
            repo.files.into_iter().map(move |file| {
                let (folder, path) = (repo.folder.clone(), file.path.clone());
                (DefinitionPlace::Repo { folder, path }, file)
            })
        });
        yours.chain(repos)
    }
}

impl Places<Loop> {
    pub fn read_loops(home: &Path, folders: &[Folder]) -> Places<Loop> {
        let arms = Places::read(home, folders, &ARMS);
        let mut loops = Places::read(home, folders, &LOOPS);
        let mut shared: BTreeSet<String> = shipped_arms().into_iter().map(|arm| arm.name).collect();
        shared.extend(names(&arms.yours));
        let in_a_repo = arms.repos.iter().flat_map(|repo| names(&repo.files));
        let anywhere = shared.iter().cloned().chain(in_a_repo).collect();
        refuse_unknown_arms(&mut loops.yours, &anywhere);
        for (loops, arms) in loops.repos.iter_mut().zip(&arms.repos) {
            let here = shared.iter().cloned().chain(names(&arms.files)).collect();
            refuse_unknown_arms(&mut loops.files, &here);
        }
        loops
    }
}

pub fn names<T>(files: &[DefinitionFile<T>]) -> impl Iterator<Item = String> {
    files.iter().map(|file| file.name.clone())
}

fn refuse_unknown_arms(loops: &mut [DefinitionFile<Loop>], arms: &BTreeSet<String>) {
    for file in loops {
        let unknown = file.read.as_ref().ok().and_then(|read| {
            let mut named = read.fields.stages().flat_map(|stage| &stage.arms);
            named.find(|arm| !arms.contains(*arm)).cloned()
        });
        if let Some(arm) = unknown {
            let message = format!("No arm is named {arm}.");
            file.read = Err(error_at(&file.path, &arm, message));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write(folder: &Path, name: &str, text: &str) {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join(name), text).unwrap();
    }

    fn write_loop(folder: &Path, name: &str, arm: &str) {
        let text = format!("name: {name}\nstages:\n    - stage: review\n      arms: [{arm}]\n");
        write(folder, &format!("{name}.yaml"), &text);
    }

    #[test]
    fn a_loop_can_name_only_the_arms_that_run_where_it_runs() {
        let home = tempfile::tempdir().unwrap();
        let api = tempfile::tempdir().unwrap();
        let web = tempfile::tempdir().unwrap();
        let arm = "name: sql-check\nprompt: Check the SQL.\n";
        write(&api.path().join(".tako/arms"), "sql-check.yaml", arm);
        write_loop(&home.path().join("loops"), "yours", "sql-check");
        write_loop(&api.path().join(".tako/loops"), "careful", "sql-check");
        write_loop(&web.path().join(".tako/loops"), "careful", "sql-check");
        let folders = [&api, &web].map(|repo| (repo.path().to_path_buf(), RepoOrFolder::Repo));

        let loops = Places::read_loops(home.path(), &folders);

        assert!(loops.yours[0].read.is_ok());
        assert!(loops.repos[0].files[0].read.is_ok());
        let error = loops.repos[1].files[0].read.as_ref().unwrap_err();
        assert_eq!(error.message, "No arm is named sql-check.");
        assert_eq!(error.line, Some(4));
    }
}
