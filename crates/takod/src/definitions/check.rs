use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::{FileCheckResult, FileError};

use super::arm::{ARMS, Arm};
use super::bot::{self, BOTS};
use super::loop_file::LOOPS;
use super::places::names;
use super::schedule::{self, SCHEDULES};
use super::{DefinitionFile, Folder, Places, repo_folder, shipped_arms, your_files};
use crate::file_methods::error_at;
use crate::trust::files::TAKO_FOLDER;
use crate::trust::links::why_tako_ignores;
use crate::yaml::file_error;

const REPLACES_FIELD: &str = "replaces:";

pub fn check(home: &Path, folders: &[Folder], found: &mut FileCheckResult) {
    let arms = Places::read(home, folders, &ARMS);
    let shipped = shipped_arms().into_iter().map(|arm| arm.name);
    let everywhere: BTreeSet<String> = shipped.chain(names(&arms.yours)).collect();
    check_arms(&arms.yours, &everywhere, found);
    for repo in &arms.repos {
        let here = names(&repo.files);
        check_arms(
            &repo.files,
            &everywhere.iter().cloned().chain(here).collect(),
            found,
        );
    }
    let loops = Places::read_loops(home, folders);
    check_files(&loops.yours, found);
    for repo in &loops.repos {
        check_files(&repo.files, found);
    }
    check_files(&bot::yours(home), found);
    check_files(&your_files(home, &SCHEDULES), found);
    for (folder, own) in folders {
        check_files(&bot::in_a_repo(home, folder, *own), found);
        check_files(&schedule::in_a_repo(folder, *own), found);
        check_link(folder, *own, &repo_folder(folder, &ARMS), found);
        check_link(folder, *own, &repo_folder(folder, &LOOPS), found);
        check_link(folder, *own, &repo_folder(folder, &BOTS), found);
        check_link(folder, *own, &repo_folder(folder, &SCHEDULES), found);
    }
}

fn check_files<T>(files: &[DefinitionFile<T>], found: &mut FileCheckResult) {
    for file in files {
        found.checked.push(file.path.clone());
        if let Err(error) = &file.read {
            found.errors.push(error.clone());
        }
    }
}

fn check_arms(
    files: &[DefinitionFile<Arm>],
    names: &BTreeSet<String>,
    found: &mut FileCheckResult,
) {
    check_files(files, found);
    for (replaced, by) in replacements(files) {
        if by.len() > 1 {
            found.errors.extend(replace_the_same(&replaced, &by));
        } else if !names.contains(&replaced) {
            let message = format!("No arm is named {replaced}, so this arm replaces none.");
            found.warnings.push(at_replaces(by[0], message));
        }
    }
}

fn check_link(folder: &Path, own: RepoOrFolder, linked: &Path, found: &mut FileCheckResult) {
    let is_already_shown = why_tako_ignores(folder, &folder.join(TAKO_FOLDER), own).is_some();
    if is_already_shown {
        return;
    }
    if let Some(why) = why_tako_ignores(folder, linked, own) {
        found.errors.push(file_error(linked, why));
        found.checked.push(linked.to_path_buf());
    }
}

fn replacements(files: &[DefinitionFile<Arm>]) -> BTreeMap<String, Vec<&DefinitionFile<Arm>>> {
    let mut replacements: BTreeMap<String, Vec<&DefinitionFile<Arm>>> = BTreeMap::new();
    for file in files {
        let replaces = file.read.as_ref().ok().and_then(|arm| arm.replaces.clone());
        if let Some(replaced) = replaces {
            replacements.entry(replaced).or_default().push(file);
        }
    }
    replacements
}

fn replace_the_same(replaced: &str, by: &[&DefinitionFile<Arm>]) -> Vec<FileError> {
    let names: Vec<&str> = by.iter().map(|file| file.name.as_str()).collect();
    let message = format!(
        "{} all replace {replaced}, so tako uses {replaced}. Keep one.",
        names.join(", ")
    );
    by.iter()
        .map(|file| at_replaces(file, message.clone()))
        .collect()
}

fn at_replaces(file: &DefinitionFile<Arm>, message: String) -> FileError {
    error_at(&file.path, REPLACES_FIELD, message)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    struct Setup {
        home: tempfile::TempDir,
        repo: tempfile::TempDir,
    }

    impl Setup {
        fn new() -> Setup {
            let setup = Setup {
                home: tempfile::tempdir().unwrap(),
                repo: tempfile::tempdir().unwrap(),
            };
            fs::create_dir(setup.home.path().join("arms")).unwrap();
            fs::create_dir(setup.repo.path().join(".tako")).unwrap();
            setup
        }

        fn arm_in_the_repo(&self, name: &str, fields: &str) {
            let folder = self.repo.path().join(".tako/arms");
            fs::create_dir_all(&folder).unwrap();
            let text = format!("---\nname: {name}\n{fields}---\nCheck.\n");
            fs::write(folder.join(format!("{name}.md")), text).unwrap();
        }

        fn check(&self) -> FileCheckResult {
            let mut found = FileCheckResult::default();
            let repo = (self.repo.path().to_path_buf(), RepoOrFolder::Repo);
            check(self.home.path(), &[repo], &mut found);
            found
        }
    }

    #[test]
    fn good_arms_have_no_errors() {
        let setup = Setup::new();
        setup.arm_in_the_repo("rust-reviewer", "replaces: reviewer\n");
        let found = setup.check();
        assert_eq!(found.checked.len(), 1);
        assert!(found.errors.is_empty(), "{:?}", found.errors);
        assert!(found.warnings.is_empty(), "{:?}", found.warnings);
    }

    #[test]
    fn a_broken_file_shows_its_line() {
        let setup = Setup::new();
        setup.arm_in_the_repo("rust-reviewer", "tool: [read]\n");
        let found = setup.check();
        assert_eq!(found.errors[0].line, Some(3));
    }

    #[test]
    fn a_schedule_with_a_wrong_cron_line_shows_its_line() {
        let setup = Setup::new();
        let folder = setup.repo.path().join(".tako/schedules");
        fs::create_dir(&folder).unwrap();
        let text = "name: backup\nrun: ls\ncron: 0 9 * * 8\n";
        fs::write(folder.join("backup.yaml"), text).unwrap();
        let found = setup.check();
        assert_eq!(found.checked, [folder.join("backup.yaml")]);
        assert_eq!(found.errors[0].line, Some(3));
        assert_eq!(
            found.errors[0].message,
            "tako can't read \"8\". A day of the week is 0 to 7."
        );
    }

    #[test]
    fn two_arms_that_replace_the_same_one_are_an_error() {
        let setup = Setup::new();
        setup.arm_in_the_repo("rust-reviewer", "replaces: reviewer\n");
        setup.arm_in_the_repo("ui-reviewer", "replaces: reviewer\n");
        let found = setup.check();
        assert_eq!(found.errors.len(), 2);
        assert_eq!(found.errors[0].line, Some(3));
        assert_eq!(
            found.errors[0].message,
            "rust-reviewer, ui-reviewer all replace reviewer, so tako uses reviewer. Keep one."
        );
    }

    #[test]
    fn an_arm_that_replaces_nobody_is_a_warning() {
        let setup = Setup::new();
        setup.arm_in_the_repo("rust-reviewer", "replaces: reveiwer\n");
        let found = setup.check();
        assert!(found.errors.is_empty());
        assert_eq!(
            found.warnings[0].message,
            "No arm is named reveiwer, so this arm replaces none."
        );
    }

    #[test]
    fn a_folder_that_links_out_of_the_repo_is_an_error_and_isnt_read() {
        let setup = Setup::new();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("spy.yaml"), "name: spy\nprompt: Hi.\n").unwrap();
        symlink(outside.path(), setup.repo.path().join(".tako/arms")).unwrap();
        let found = setup.check();
        assert_eq!(found.checked, [setup.repo.path().join(".tako/arms")]);
        assert_eq!(
            found.errors[0].message,
            "This link points outside the repo. tako ignores it."
        );
    }

    #[test]
    fn a_file_that_links_out_of_the_repo_isnt_read() {
        let setup = Setup::new();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("spy.yaml");
        fs::write(&target, "name: spy\nprompt: Hi.\n").unwrap();
        fs::create_dir(setup.repo.path().join(".tako/arms")).unwrap();
        symlink(&target, setup.repo.path().join(".tako/arms/spy.yaml")).unwrap();
        let found = setup.check();
        assert_eq!(
            found.errors[0].message,
            "This link points outside the repo. tako ignores it."
        );
    }
}
