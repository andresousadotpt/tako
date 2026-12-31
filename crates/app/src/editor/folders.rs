use std::fs;
use std::path::{Component, Path, PathBuf};

use tako_protocol::session::SessionInfo;
use tako_protocol::storage::RepoId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionFolder {
    pub path: PathBuf,
    pub badge: String,
    pub repo: Option<RepoId>,
    pub is_worktree: bool,
    pub ask_from: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionFolders {
    folders: Vec<SessionFolder>,
}

#[derive(Debug, Default)]
pub struct RealFolders {
    folders: Vec<(PathBuf, SessionFolder)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub folder: SessionFolder,
    pub path: PathBuf,
}

impl Place {
    pub fn real_folder(&self) -> Option<PathBuf> {
        real_folder(&self.folder)
    }
}

impl SessionFolders {
    pub fn of(info: &SessionInfo) -> SessionFolders {
        let worktrees = info.arms.iter().filter_map(|arm| {
            let worktree = arm.worktree.clone()?;
            let repo = info.repos.iter().find(|repo| repo.repo == arm.repo);
            Some(SessionFolder {
                ask_from: repo.map_or_else(|| worktree.clone(), |repo| repo.folder.clone()),
                path: worktree,
                badge: arm.repo.0.clone(),
                repo: Some(arm.repo.clone()),
                is_worktree: true,
            })
        });
        let folders = info.folders.iter().map(|folder| {
            let repo = info.newest_repo_of(folder);
            SessionFolder {
                path: folder.clone(),
                badge: match repo {
                    Some(repo) => repo.0.clone(),
                    None if info.is_scratch(folder) => folder.display().to_string(),
                    None => name_of(folder),
                },
                repo: repo.cloned(),
                is_worktree: false,
                ask_from: folder.clone(),
            }
        });
        SessionFolders {
            folders: worktrees.chain(folders).collect(),
        }
    }

    pub fn only(folder: &Path) -> SessionFolders {
        SessionFolders {
            folders: vec![SessionFolder {
                path: folder.to_path_buf(),
                badge: name_of(folder),
                repo: None,
                is_worktree: false,
                ask_from: folder.to_path_buf(),
            }],
        }
    }

    pub fn names(&self, path: &Path) -> bool {
        self.named_place(path).is_some()
    }

    pub fn named_place(&self, path: &Path) -> Option<Place> {
        let holds_it = |folder: &&SessionFolder| is_plain(path) && path != folder.path;
        self.folders
            .iter()
            .filter(holds_it)
            .filter_map(|folder| {
                Some(Place {
                    folder: folder.clone(),
                    path: path.strip_prefix(&folder.path).ok()?.to_path_buf(),
                })
            })
            .min_by_key(depth)
    }

    pub fn place_of(&self, real_path: &Path) -> Option<Place> {
        self.real().place_of(real_path)
    }

    pub fn real(&self) -> RealFolders {
        let real = |folder: &SessionFolder| Some((real_folder(folder)?, folder.clone()));
        RealFolders {
            folders: self.folders.iter().filter_map(real).collect(),
        }
    }
}

impl RealFolders {
    pub fn place_of(&self, real_path: &Path) -> Option<Place> {
        let holds_it = |(real_folder, folder): &(PathBuf, SessionFolder)| {
            Some(Place {
                folder: folder.clone(),
                path: real_path.strip_prefix(real_folder).ok()?.to_path_buf(),
            })
        };
        self.folders.iter().filter_map(holds_it).min_by_key(depth)
    }
}

fn depth(place: &Place) -> usize {
    place.path.components().count()
}

fn real_folder(folder: &SessionFolder) -> Option<PathBuf> {
    if folder.is_worktree && folder.path.is_symlink() {
        return None;
    }
    fs::canonicalize(&folder.path).ok()
}

fn is_plain(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .all(|part| matches!(part, Component::RootDir | Component::Normal(_)))
}

fn name_of(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
impl SessionFolders {
    pub fn with(folders: &[(&Path, bool)]) -> SessionFolders {
        SessionFolders {
            folders: folders
                .iter()
                .map(|(path, is_worktree)| SessionFolder {
                    path: path.to_path_buf(),
                    badge: name_of(path),
                    repo: None,
                    is_worktree: *is_worktree,
                    ask_from: path.to_path_buf(),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use serde_json::json;

    use super::*;

    fn info(repos: &[&str]) -> SessionInfo {
        let repos: Vec<_> = repos
            .iter()
            .map(|repo| json!({"repo": repo, "folder": "/work/course"}))
            .collect();
        serde_json::from_value(json!({
            "session": "exercises",
            "folders": ["/work/course"],
            "repos": repos,
            "mode": "ask",
            "model": null,
            "arms": [],
        }))
        .unwrap()
    }

    #[test]
    fn a_plain_folder_that_became_a_repo_is_the_repo() {
        let folder_of = |repos: &[&str]| {
            let folders = SessionFolders::of(&info(repos));
            let place = folders.named_place(Path::new("/work/course/a.md")).unwrap();
            (place.folder.badge, place.folder.repo.unwrap().0)
        };
        let both = |repo: &str| (repo.to_string(), repo.to_string());
        assert_eq!(folder_of(&["folder/1a2b"]), both("folder/1a2b"));
        assert_eq!(
            folder_of(&["folder/1a2b", "local/9f2c"]),
            both("local/9f2c")
        );
    }

    #[test]
    fn a_scratch_folder_with_no_folder_id_keeps_its_path_so_it_gets_no_badge() {
        let badge = |scratch: Option<&str>| {
            let mut info = info(&[]);
            info.scratch = scratch.map(PathBuf::from);
            let folders = SessionFolders::of(&info);
            let place = folders.named_place(Path::new("/work/course/a.md"));
            place.unwrap().folder.badge
        };
        assert_eq!(badge(Some("/work/course")), "/work/course");
        assert_eq!(badge(None), "course");
    }

    #[test]
    fn a_path_outside_the_folders_is_not_named() {
        let folders = SessionFolders::with(&[(Path::new("/work/api"), false)]);
        let named = [
            ("/work/api/src/net.ts", true),
            ("/work/api", false),
            ("/work/api-keys/a.txt", false),
            ("/work/api/../other/a.txt", false),
            ("src/net.ts", false),
            ("/etc/hosts", false),
        ];
        for (path, is_named) in named {
            assert_eq!(folders.names(Path::new(path)), is_named, "{path}");
        }
    }

    #[test]
    fn a_missing_file_has_a_place_by_its_name() {
        let (repo, package) = (Path::new("/work/api"), Path::new("/work/api/packages/web"));
        let folders = SessionFolders::with(&[(repo, false), (package, false)]);
        let gone = folders.named_place(&package.join("gone.ts")).unwrap();
        assert_eq!(gone.folder.path, package);
        assert_eq!(gone.path, Path::new("gone.ts"));
        assert_eq!(folders.named_place(Path::new("/work/other/a.ts")), None);
    }

    #[test]
    fn the_deepest_folder_holds_the_file() {
        let root = tempfile::tempdir().unwrap();
        let outer = root.path().canonicalize().unwrap();
        let inner = outer.join("packages/web");
        fs::create_dir_all(&inner).unwrap();
        let folders = SessionFolders::with(&[(&outer, false), (&inner, false)]);
        let place = folders.place_of(&inner.join("src/a.ts")).unwrap();
        assert_eq!(place.folder.path, inner);
        assert_eq!(place.path, Path::new("src/a.ts"));
    }

    #[test]
    fn a_worktree_that_became_a_link_holds_nothing() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let (secret, worktree) = (root.join("secret"), root.join("worktree"));
        fs::create_dir(&secret).unwrap();
        symlink(&secret, &worktree).unwrap();
        let as_worktree = SessionFolders::with(&[(&worktree, true)]);
        let as_your_folder = SessionFolders::with(&[(&worktree, false)]);
        assert_eq!(as_worktree.place_of(&secret.join("key")), None);
        assert!(as_your_folder.place_of(&secret.join("key")).is_some());
    }
}
