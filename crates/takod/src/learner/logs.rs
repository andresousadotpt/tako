use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use tako_protocol::storage::{FOLDER_HOST, LOCAL_HOST, RepoId};

use super::LEARNER_FOLDER;
use super::events::EVENTS_FILE;
use super::log::Log;
use crate::trust::record::{REPOS_FOLDER, repo_folder};

const OWN_FOLDERS: [&str; 6] = [
    "trusted",
    "trusted.new",
    "trusted.old",
    "trusted-before",
    "program_files",
    "practice",
];

pub struct Logs {
    home: PathBuf,
    pub no_repo: Log,
    pub repos: BTreeMap<RepoId, Log>,
}

impl Logs {
    pub fn read(home: &Path) -> Logs {
        let repos = repos_with(EVENTS_FILE, home);
        let read = |repo: RepoId| {
            let log = Log::read(repo_folder(home, &repo).join(EVENTS_FILE));
            (repo, log)
        };
        Logs {
            home: home.to_path_buf(),
            no_repo: Log::read(home.join(LEARNER_FOLDER).join(EVENTS_FILE)),
            repos: repos.into_iter().map(read).collect(),
        }
    }

    pub fn of_repo(&mut self, repo: &RepoId) -> &mut Log {
        let path = repo_folder(&self.home, repo).join(EVENTS_FILE);
        self.repos
            .entry(repo.clone())
            .or_insert_with(|| Log::read(path))
    }

    pub fn read_again(&mut self) -> bool {
        let mut has_changed = self.no_repo.has_changed_on_disk();
        has_changed |= self.repos.values().any(Log::has_changed_on_disk);
        let on_disk = repos_with(EVENTS_FILE, &self.home);
        has_changed |= on_disk.iter().any(|repo| !self.repos.contains_key(repo));
        if has_changed {
            *self = Logs::read(&self.home);
        }
        has_changed
    }

    pub fn all(&self) -> impl Iterator<Item = &Log> {
        self.repos.values().chain([&self.no_repo])
    }
}

pub fn repos_with(wanted: &str, home: &Path) -> Vec<RepoId> {
    let mut found = Vec::new();
    find_repos(
        wanted,
        &home.join(REPOS_FOLDER),
        &mut Vec::new(),
        &mut found,
    );
    found
}

fn find_repos(wanted: &str, folder: &Path, names: &mut Vec<String>, found: &mut Vec<RepoId>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() && name == wanted && !names.is_empty() {
            found.push(RepoId(names.join("/")));
        } else if kind.is_dir() && !is_takos_own(names, &name) {
            names.push(name);
            find_repos(wanted, &entry.path(), names, found);
            names.pop();
        }
    }
}

fn is_takos_own(above: &[String], name: &str) -> bool {
    let has_a_short_id = matches!(above, [host, _] if host == LOCAL_HOST || host == FOLDER_HOST);
    (above.len() > 2 || has_a_short_id) && OWN_FOLDERS.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const READ: &str = "{\"at\":\"2026-12-28T10:04:00Z\",\"kind\":\"read\",\"files\":[\"a.ts\"]}\n";

    fn write_log(home: &Path, folder: &str) {
        let folder = home.join(REPOS_FOLDER).join(folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(EVENTS_FILE), READ).unwrap();
    }

    fn found(logs: &Logs) -> Vec<&str> {
        logs.repos.keys().map(|repo| repo.0.as_str()).collect()
    }

    #[test]
    fn finds_every_repo_but_no_file_that_came_from_a_repo() {
        let home = tempfile::tempdir().unwrap();
        for folder in [
            "github.com/acme/api",
            "github.com/acme/trusted",
            "local/9f2c",
            "local/9f2c/trusted",
            "github.com/acme/api/trusted/tools",
            "github.com/acme/api/program_files/tools",
        ] {
            write_log(home.path(), folder);
        }
        let logs = Logs::read(home.path());
        assert_eq!(
            found(&logs),
            [
                "github.com/acme/api",
                "github.com/acme/trusted",
                "local/9f2c"
            ]
        );
    }

    #[test]
    fn a_repo_folder_that_moves_takes_its_log_along() {
        let home = tempfile::tempdir().unwrap();
        write_log(home.path(), "folder/9f2c");
        let mut logs = Logs::read(home.path());
        assert!(!logs.read_again());
        let repos = home.path().join(REPOS_FOLDER);
        fs::create_dir_all(repos.join("github.com/acme")).unwrap();
        fs::rename(repos.join("folder/9f2c"), repos.join("github.com/acme/api")).unwrap();
        assert!(logs.read_again());
        assert_eq!(found(&logs), ["github.com/acme/api"]);
    }
}
