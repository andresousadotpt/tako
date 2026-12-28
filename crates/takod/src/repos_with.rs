use std::fs;
use std::path::Path;

use tako_protocol::storage::{FOLDER_HOST, LOCAL_HOST, RepoId};

use crate::trust::record::REPOS_FOLDER;

const OWN_FOLDERS: [&str; 6] = [
    "trusted",
    "trusted.new",
    "trusted.old",
    "trusted-before",
    "program_files",
    "practice",
];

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
        let is_own_folder = kind.is_dir() && is_takos_own(names, &name);
        if name == wanted && (is_own_folder || (kind.is_file() && !names.is_empty())) {
            found.push(RepoId(names.join("/")));
        } else if kind.is_dir() && !is_own_folder {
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
