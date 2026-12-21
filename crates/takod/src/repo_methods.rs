use std::collections::HashSet;

use tako_protocol::session::SessionRepo;
use tako_protocol::storage::{ListedRepo, RepoListResult};

use crate::sessions::file::SessionFile;

pub fn list(newest_first: &[SessionFile]) -> RepoListResult {
    let mut listed_folders = HashSet::new();
    let mut repos: Vec<ListedRepo> = Vec::new();
    for entry in newest_first.iter().flat_map(current_repos) {
        if !listed_folders.insert(&entry.folder) {
            continue;
        }
        match repos.iter_mut().find(|listed| listed.repo == entry.repo) {
            Some(listed) => listed.folders.push(entry.folder.clone()),
            None => repos.push(ListedRepo {
                repo: entry.repo.clone(),
                folders: vec![entry.folder.clone()],
            }),
        }
    }
    RepoListResult { repos }
}

fn current_repos(file: &SessionFile) -> impl Iterator<Item = &SessionRepo> {
    file.repos.iter().enumerate().filter_map(|(index, entry)| {
        let mut later = file.repos[index + 1..].iter();
        let is_current = later.all(|other| other.folder != entry.folder);
        is_current.then_some(entry)
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::agent::PermissionMode;
    use tako_protocol::storage::RepoId;
    use tako_protocol::types::SessionId;

    use super::*;

    fn session(repos: &[(&str, &str)]) -> SessionFile {
        let folders = repos.iter().map(|(folder, _)| PathBuf::from(folder));
        let mut file = SessionFile::new(
            SessionId("api".to_string()),
            PermissionMode::AcceptEdits,
            folders.collect(),
        );
        let identified: Vec<_> = repos
            .iter()
            .map(|(folder, repo)| (PathBuf::from(folder), Some(RepoId(repo.to_string()))))
            .collect();
        file.add_repos(&identified);
        file
    }

    fn listed(files: &[SessionFile]) -> Vec<(String, Vec<PathBuf>)> {
        list(files)
            .repos
            .into_iter()
            .map(|listed| (listed.repo.0, listed.folders))
            .collect()
    }

    fn row(repo: &str, folders: &[&str]) -> (String, Vec<PathBuf>) {
        (
            repo.to_string(),
            folders.iter().map(PathBuf::from).collect(),
        )
    }

    #[test]
    fn the_newest_session_comes_first() {
        let files = [
            session(&[("/work/api", "acme/api")]),
            session(&[("/repos/web", "acme/web"), ("/repos/api", "acme/api")]),
            session(&[("/work/api", "acme/api")]),
        ];
        assert_eq!(
            listed(&files),
            [
                row("acme/api", &["/work/api", "/repos/api"]),
                row("acme/web", &["/repos/web"]),
            ]
        );
    }

    #[test]
    fn a_folder_shows_only_under_its_newest_repo_id() {
        let changed = session(&[
            ("/repos/api", "local/9f2c"),
            ("/repos/api", "github.com/acme/api"),
        ]);
        let old = session(&[("/repos/api", "local/9f2c")]);
        assert_eq!(
            listed(&[changed, old]),
            [row("github.com/acme/api", &["/repos/api"])]
        );
    }

    #[test]
    fn no_sessions_give_no_repos() {
        assert!(list(&[]).repos.is_empty());
    }
}
