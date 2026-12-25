use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::storage::RepoId;

use crate::daemon::Daemon;
use crate::folder_id;
use crate::sandbox_rules::CARGO_LOGINS;
use crate::sessions::file::SessionFile;
use crate::trust::record::create_folder;

pub const CARGO_FOLDERS: &str = "cargo";
const LIBRARIES: &str = "registry";
const GIT_LIBRARIES: &str = "git";

pub fn create(
    home: &Path,
    tako_home: &Path,
    repo: &RepoId,
    repo_folder: &Path,
) -> io::Result<PathBuf> {
    let all = tako_home.join(CARGO_FOLDERS);
    let folder = all.join(&repo.0);
    if let Some(old) = folder_id::before_the_first_commit(repo_folder, repo) {
        move_libraries(&all.join(&old.0), &folder)?;
    }
    create_folder(&folder.join(LIBRARIES))?;
    create_folder(&folder.join(GIT_LIBRARIES))?;
    for login in CARGO_LOGINS {
        link_login(&home.join(login), &folder)?;
    }
    Ok(folder)
}

fn move_libraries(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_dir() || to.exists() {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        create_folder(parent)?;
    }
    fs::rename(from, to)
}

fn link_login(login: &Path, folder: &Path) -> io::Result<()> {
    let link = folder.join(login.file_name().unwrap_or_default());
    match fs::remove_file(&link) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    if login.is_file() {
        symlink(login, link)?;
    }
    Ok(())
}

pub async fn remove_unused(daemon: &Arc<Daemon>, deleted: &SessionFile) {
    let listed = daemon.list_repos().repos;
    let mut used: BTreeSet<RepoId> = listed.into_iter().map(|listed| listed.repo).collect();
    let open_folders: BTreeSet<PathBuf> = daemon
        .list_sessions()
        .sessions
        .into_iter()
        .flat_map(|session| session.folders)
        .collect();
    used.extend(
        open_folders
            .iter()
            .filter_map(|folder| folder_id::of(folder).ok()),
    );
    let is_used = |folder: &Path| match deleted.newest_repo_of(folder) {
        Some(repo) => used.contains(repo),
        None => open_folders.contains(folder),
    };
    let folders: Vec<PathBuf> = deleted
        .folders
        .iter()
        .filter(|folder| !is_used(folder))
        .filter_map(|folder| fs::canonicalize(folder).ok())
        .collect();
    daemon.language_servers().hold(&folders).await;
    let all = daemon.config().home.join(CARGO_FOLDERS);
    let removed = tokio::task::spawn_blocking(move || keep_only(&all, &used)).await;
    if let Err(error) = removed.map_err(io::Error::from).flatten() {
        tracing::warn!(?error, "can't remove the Cargo folders of old repos");
    }
    daemon.language_servers().forget(&folders);
}

fn keep_only(all: &Path, used: &BTreeSet<RepoId>) -> io::Result<()> {
    for folder in cargo_folders_in(all)? {
        let is_used = used.iter().any(|repo| folder == all.join(&repo.0));
        if !is_used {
            fs::remove_dir_all(&folder)?;
        }
    }
    Ok(())
}

fn cargo_folders_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    if folder.join(LIBRARIES).is_dir() && folder.join(GIT_LIBRARIES).is_dir() {
        return Ok(vec![folder.to_path_buf()]);
    }
    let mut found = Vec::new();
    for inside in folders_in(folder)? {
        found.extend(cargo_folders_in(&inside)?);
    }
    Ok(found)
}

pub fn folders_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut folders = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            folders.push(entry.path());
        }
    }
    Ok(folders)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::TestRepo;

    fn repo(id: &str) -> RepoId {
        RepoId(id.to_string())
    }

    fn create_for(home: &Path, id: &str) -> io::Result<PathBuf> {
        create(home, home, &repo(id), home)
    }

    #[test]
    fn the_libraries_of_a_folder_move_to_its_repo_after_the_first_commit() {
        let home = tempfile::tempdir().unwrap();
        let course = TestRepo::new();
        let of = |id: &RepoId| create(home.path(), home.path(), id, course.path()).unwrap();
        let before = of(&folder_id::of(course.path()).unwrap());
        fs::write(before.join(LIBRARIES).join("a.crate"), "library").unwrap();
        let after = of(&repo("local/abc"));
        assert!(after.join(LIBRARIES).join("a.crate").is_file());
        assert!(!before.exists());
    }

    #[test]
    fn only_the_folders_of_used_repos_stay() {
        let home = tempfile::tempdir().unwrap();
        let api = create_for(home.path(), "git.example.com/acme/api").unwrap();
        let web = create_for(home.path(), "git.example.com/acme/web").unwrap();
        let old = create_for(home.path(), "local/abc").unwrap();
        fs::write(old.join(LIBRARIES).join("a.crate"), "library").unwrap();
        let used = BTreeSet::from([repo("git.example.com/acme/api")]);
        keep_only(&home.path().join(CARGO_FOLDERS), &used).unwrap();
        assert!(api.is_dir());
        assert!(!web.exists());
        assert!(!old.exists());
    }

    #[test]
    fn no_folder_yet_is_no_error() {
        let home = tempfile::tempdir().unwrap();
        keep_only(&home.path().join(CARGO_FOLDERS), &BTreeSet::new()).unwrap();
    }

    #[test]
    fn your_logins_are_links_that_go_when_the_login_goes() {
        let home = tempfile::tempdir().unwrap();
        let login = home.path().join(".cargo/credentials.toml");
        fs::create_dir(home.path().join(".cargo")).unwrap();
        fs::write(&login, "").unwrap();
        let again = || {
            create(
                home.path(),
                &home.path().join(".tako"),
                &repo("local/abc"),
                home.path(),
            )
        };
        let link = again().unwrap().join("credentials.toml");
        assert_eq!(fs::read_link(&link).unwrap(), login);
        fs::remove_file(&login).unwrap();
        again().unwrap();
        assert!(!link.is_symlink());
    }
}
