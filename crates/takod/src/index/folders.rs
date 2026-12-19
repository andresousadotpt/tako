use std::fs;
use std::io;
use std::path::Path;

use crate::index::cache::create_private_folder;

const REPOS: &str = "repos";
const MEMORY: &str = "memory";

#[derive(Debug, PartialEq, Eq)]
pub enum Move {
    Moved,
    NoData,
    BothExist,
}

pub fn move_repo_data(home: &Path, old_repo: &str, new_repo: &str) -> io::Result<Move> {
    let repos = home.join(REPOS);
    if repos.join(new_repo).exists() {
        let has_old = repos.join(old_repo).exists();
        return Ok(if has_old {
            Move::BothExist
        } else {
            Move::NoData
        });
    }
    let mut moved = false;
    for folder in [REPOS, MEMORY] {
        let base = home.join(folder);
        moved |= move_folder(&base.join(old_repo), &base.join(new_repo))?;
    }
    Ok(if moved { Move::Moved } else { Move::NoData })
}

fn move_folder(from: &Path, to: &Path) -> io::Result<bool> {
    if !from.is_dir() || to.exists() {
        return Ok(false);
    }
    if let Some(parent) = to.parent() {
        create_private_folder(parent)?;
    }
    fs::rename(from, to)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_the_repo_folder_and_its_bot_memory() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        fs::create_dir_all(home.join("repos/local/9f2c")).unwrap();
        fs::write(home.join("repos/local/9f2c/knowledge.md"), "rules\n").unwrap();
        fs::create_dir_all(home.join("memory/local/9f2c/triage")).unwrap();
        let moved = move_repo_data(home, "local/9f2c", "github.com/acme/api").unwrap();
        assert_eq!(moved, Move::Moved);
        assert!(
            home.join("repos/github.com/acme/api/knowledge.md")
                .is_file()
        );
        assert!(home.join("memory/github.com/acme/api/triage").is_dir());
        assert!(!home.join("repos/local/9f2c").exists());
    }

    #[test]
    fn keeps_both_when_the_new_folder_exists() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        fs::create_dir_all(home.join("repos/local/9f2c")).unwrap();
        fs::create_dir_all(home.join("repos/github.com/acme/api")).unwrap();
        let moved = move_repo_data(home, "local/9f2c", "github.com/acme/api").unwrap();
        assert_eq!(moved, Move::BothExist);
        assert!(home.join("repos/local/9f2c").is_dir());
    }

    #[test]
    fn a_repo_with_no_data_moves_nothing() {
        let home = tempfile::tempdir().unwrap();
        let moved = move_repo_data(home.path(), "local/9f2c", "github.com/acme/api").unwrap();
        assert_eq!(moved, Move::NoData);
    }
}
