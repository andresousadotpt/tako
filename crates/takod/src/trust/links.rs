use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use tako_protocol::repo_or_folder::RepoOrFolder;

const HASH_CONTEXT: &str = "tako repo trust: a link out of the repo";
const MAX_LINKS_IN_A_CHAIN: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideLink {
    pub target: PathBuf,
    pub real: Option<PathBuf>,
}

impl OutsideLink {
    pub fn at(path: &Path, real_folder: &Path) -> Option<OutsideLink> {
        let target = fs::read_link(path).ok()?;
        let real = fs::canonicalize(path).ok();
        let stays_inside = real
            .as_ref()
            .is_some_and(|real| real.starts_with(real_folder));
        (!stays_inside).then_some(OutsideLink { target, real })
    }

    pub fn hash(&self) -> String {
        let mut hasher = blake3::Hasher::new_derive_key(HASH_CONTEXT);
        match &self.real {
            Some(real) => {
                hasher.update(b"leads to\0");
                hasher.update(real.as_os_str().as_bytes());
            }
            None => {
                hasher.update(b"broken");
            }
        }
        hasher.update(b"\0");
        hasher.update(self.target.as_os_str().as_bytes());
        hasher.finalize().to_hex().to_string()
    }

    pub fn warning(&self, an_agent_loads_it: bool, own: RepoOrFolder) -> String {
        let own = own.word();
        match (&self.real, an_agent_loads_it) {
            (Some(_), true) => format!(
                "This link points outside the {own}. The agent may follow it, but tako can't see changes there."
            ),
            (None, true) => {
                "This link is broken. The agent may follow it later, but tako can't see changes there."
                    .to_string()
            }
            (Some(_), false) => {
                format!("This link points outside the {own}. tako ignores it.")
            }
            (None, false) => "This link is broken. tako ignores it.".to_string(),
        }
    }

    pub fn shown_target(&self, home: Option<&Path>) -> String {
        let leads_to = self.real.as_ref().unwrap_or(&self.target);
        let in_home = home.and_then(|home| leads_to.strip_prefix(home).ok());
        let path = match in_home {
            Some(rest) => Path::new("~").join(rest),
            None => leads_to.clone(),
        };
        tako_terminal::visible(&path.to_string_lossy())
    }
}

pub fn first_outside_link(
    folder: &Path,
    real_folder: &Path,
    path: &Path,
) -> Option<(PathBuf, OutsideLink)> {
    let inside = path.strip_prefix(folder).ok()?;
    let mut reached = folder.to_path_buf();
    inside.components().find_map(|part| {
        reached.push(part);
        OutsideLink::at(&reached, real_folder).map(|link| (reached.clone(), link))
    })
}

pub fn why_tako_ignores(folder: &Path, file: &Path, own: RepoOrFolder) -> Option<String> {
    let real_folder = fs::canonicalize(folder).ok()?;
    let (_, link) = first_outside_link(folder, &real_folder, file)?;
    Some(link.warning(false, own))
}

pub fn places_on_the_way(link: &Path) -> Vec<PathBuf> {
    let mut places = Vec::new();
    let mut at = PathBuf::new();
    let mut left = parts_last_first(link);
    while let Some(part) = left.pop() {
        if part == ".." {
            at.pop();
            continue;
        }
        let next = at.join(&part);
        match fs::read_link(&next) {
            Ok(target) if places.len() < MAX_LINKS_IN_A_CHAIN => {
                left.extend(parts_last_first(&target));
                places.push(next);
            }
            _ => at = next,
        }
    }
    places.push(at);
    places
}

fn parts_last_first(path: &Path) -> Vec<OsString> {
    path.components()
        .rev()
        .filter(|part| *part != Component::CurDir)
        .map(|part| part.as_os_str().to_os_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use tempfile::TempDir;

    use super::*;

    struct Folders {
        _all: TempDir,
        repo: PathBuf,
        shared: PathBuf,
    }

    fn folders() -> Folders {
        let all = tempfile::tempdir().unwrap();
        let real = fs::canonicalize(all.path()).unwrap();
        let (repo, shared) = (real.join("api"), real.join("shared"));
        for folder in [&repo, &shared.join("skills"), &shared.join("other")] {
            fs::create_dir_all(folder).unwrap();
        }
        Folders {
            _all: all,
            repo,
            shared,
        }
    }

    fn relink(target: &Path, link: &Path) {
        let _ = fs::remove_file(link);
        symlink(target, link).unwrap();
    }

    fn link_to(folders: &Folders, target: &Path) -> Option<OutsideLink> {
        let link = folders.repo.join("skills");
        relink(target, &link);
        OutsideLink::at(&link, &folders.repo)
    }

    #[test]
    fn a_link_that_stays_in_the_repo_isnt_one() {
        let folders = folders();
        fs::create_dir(folders.repo.join("ours")).unwrap();
        assert_eq!(link_to(&folders, Path::new("ours")), None);
    }

    #[test]
    fn a_new_target_has_another_hash() {
        let folders = folders();
        let before = link_to(&folders, &folders.shared.join("skills")).unwrap();
        let after = link_to(&folders, &folders.shared.join("other")).unwrap();
        assert_ne!(before.hash(), after.hash());
    }

    #[test]
    fn another_way_to_write_the_same_target_has_another_hash() {
        let folders = folders();
        let before = link_to(&folders, &folders.shared.join("skills")).unwrap();
        let after = link_to(&folders, Path::new("../shared/skills")).unwrap();
        assert_eq!(before.real, after.real);
        assert_ne!(before.hash(), after.hash());
    }

    #[test]
    fn a_change_further_down_the_chain_has_another_hash() {
        let folders = folders();
        let middle = folders.shared.join("current");
        relink(&folders.shared.join("skills"), &middle);
        let before = link_to(&folders, &middle).unwrap();
        relink(&folders.shared.join("other"), &middle);
        let after = link_to(&folders, &middle).unwrap();
        assert_eq!(before.target, after.target);
        assert_ne!(before.hash(), after.hash());
    }

    #[test]
    fn a_broken_link_has_its_own_hash_and_text() {
        let folders = folders();
        let target = folders.shared.join("later");
        let broken = link_to(&folders, &target).unwrap();
        assert_eq!(broken.real, None);
        fs::create_dir(&target).unwrap();
        let works = link_to(&folders, &target).unwrap();
        assert_ne!(broken.hash(), works.hash());
        let warning = |link: &OutsideLink| link.warning(true, RepoOrFolder::Repo);
        assert_ne!(warning(&broken), warning(&works));
        let elsewhere = link_to(&folders, &folders.shared.join("never")).unwrap();
        assert_ne!(broken.hash(), elsewhere.hash());
    }

    #[test]
    fn shows_where_it_leads_with_your_home_as_a_tilde() {
        let link = OutsideLink {
            target: PathBuf::from("../shared"),
            real: Some(PathBuf::from("/Users/example/shared/skills")),
        };
        let shown = |home| link.shown_target(Some(Path::new(home)));
        assert_eq!(shown("/Users/example"), "~/shared/skills");
        assert_eq!(shown("/Users/exam"), "/Users/example/shared/skills");
    }

    #[test]
    fn a_broken_link_shows_the_target_it_holds() {
        let link = OutsideLink {
            target: PathBuf::from("../shared"),
            real: None,
        };
        assert_eq!(link.shown_target(None), "../shared");
    }

    #[test]
    fn shows_characters_that_have_no_look_of_their_own() {
        let link = OutsideLink {
            target: PathBuf::new(),
            real: Some(PathBuf::from("/shared\nskills\u{202e}")),
        };
        assert_eq!(link.shown_target(None), "/shared␊skills<U+202E>");
    }

    #[test]
    fn finds_the_link_that_a_path_goes_through() {
        let folders = folders();
        relink(&folders.shared, &folders.repo.join("config"));
        let first = |path: &str| {
            first_outside_link(&folders.repo, &folders.repo, &folders.repo.join(path))
                .map(|(place, _)| place)
        };
        assert_eq!(first("config/skills"), Some(folders.repo.join("config")));
        assert_eq!(first("config/missing"), Some(folders.repo.join("config")));
        assert_eq!(first("src/config"), None);
    }

    #[test]
    fn tako_ignores_its_own_file_when_a_link_on_the_way_leaves_the_repo() {
        let folders = folders();
        fs::create_dir(folders.repo.join("ours")).unwrap();
        relink(Path::new("ours"), &folders.repo.join(".agents"));
        let list = folders.repo.join(".agents/mcp.json");
        let why = |own| why_tako_ignores(&folders.repo, &list, own);
        assert_eq!(why(RepoOrFolder::Repo), None);
        relink(&folders.shared, &folders.repo.join(".agents"));
        for (own, expected) in [
            (
                RepoOrFolder::Repo,
                "This link points outside the repo. tako ignores it.",
            ),
            (
                RepoOrFolder::Folder,
                "This link points outside the folder. tako ignores it.",
            ),
        ] {
            assert_eq!(why(own).as_deref(), Some(expected));
        }
        relink(Path::new("../missing"), &folders.repo.join(".agents"));
        let broken = why(RepoOrFolder::Repo);
        let expected = "This link is broken. tako ignores it.";
        assert_eq!(broken.as_deref(), Some(expected));
    }

    #[test]
    fn a_link_that_an_agent_loads_names_the_repo_or_the_folder() {
        let folders = folders();
        let link = link_to(&folders, &folders.shared.join("skills")).unwrap();
        assert_eq!(
            link.warning(true, RepoOrFolder::Repo),
            "This link points outside the repo. The agent may follow it, but tako can't see changes there."
        );
        assert_eq!(
            link.warning(true, RepoOrFolder::Folder),
            "This link points outside the folder. The agent may follow it, but tako can't see changes there."
        );
    }

    #[test]
    fn lists_each_link_on_the_way_and_the_end() {
        let folders = folders();
        let link = folders.repo.join("skills");
        let middle = folders.repo.join("vendor");
        relink(&folders.shared, &middle);
        relink(Path::new("vendor/skills"), &link);
        assert_eq!(
            places_on_the_way(&link),
            [link, middle, folders.shared.join("skills")]
        );
    }

    #[test]
    fn links_that_point_at_each_other_end() {
        let folders = folders();
        let link = folders.repo.join("skills");
        relink(Path::new("skills"), &link);
        assert!(OutsideLink::at(&link, &folders.repo).is_some());
        assert!(places_on_the_way(&link).len() <= MAX_LINKS_IN_A_CHAIN + 1);
    }
}
