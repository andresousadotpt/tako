use std::fs;
use std::path::{Component, Path, PathBuf};

use tako_protocol::storage::RepoId;

use super::choices::FolderKind;
use crate::scratch::{self, SCRATCH};
use crate::sessions::file::SessionFile;
use crate::worktrees::WORKTREES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub folder: PathBuf,
    pub real_folder: PathBuf,
    pub kind: FolderKind,
    pub repo: Option<RepoId>,
    pub trusted_as: PathBuf,
    pub session_folders: Vec<PathBuf>,
}

impl Place {
    pub fn of(file: &SessionFile, home: &Path, path: &Path) -> Option<(Place, PathBuf)> {
        let path = real_file(path)?;
        let place = places(file, home)
            .into_iter()
            .filter(|place| path.starts_with(&place.real_folder))
            .max_by_key(|place| place.real_folder.components().count())?;
        let is_another_arms_worktree = place.kind == FolderKind::YourFolder
            && path.starts_with(real_or_same(&home.join(WORKTREES)));
        (!is_another_arms_worktree).then_some((place, path))
    }

    pub fn of_your_repo(
        home: &Path,
        folder: PathBuf,
        repo: &RepoId,
        session_folders: Vec<PathBuf>,
    ) -> Option<Place> {
        let real_folder = fs::canonicalize(&folder).ok()?;
        let is_an_arms_worktree = real_folder.starts_with(real_or_same(&home.join(WORKTREES)));
        (!is_an_arms_worktree).then(|| Place {
            real_folder,
            kind: FolderKind::YourFolder,
            repo: Some(repo.clone()),
            trusted_as: folder.clone(),
            session_folders,
            folder,
        })
    }

    pub fn choice_is_kept_for(&self, repo: &RepoId) -> RepoId {
        match self.kind {
            FolderKind::ScratchFolder => RepoId(SCRATCH.to_string()),
            FolderKind::YourFolder | FolderKind::ArmsWorktree => repo.clone(),
        }
    }

    pub fn shown_path(&self, real: &Path) -> PathBuf {
        match real.strip_prefix(&self.real_folder) {
            Ok(inside) => self.folder.join(inside),
            Err(_) => real.to_path_buf(),
        }
    }
}

pub fn places(file: &SessionFile, home: &Path) -> Vec<Place> {
    let scratch = scratch::own_folder(home, file);
    let is_scratch = |folder: &PathBuf| scratch.as_ref() == Some(folder);
    let can_run_in = |folder: &&PathBuf| !is_scratch(folder) || scratch::is_in_place(home, folder);
    let your_folders = file.folders.iter().filter(can_run_in).map(|folder| {
        let repo = file
            .newest_repo_of(folder)
            .filter(|repo| !repo.is_a_folder())
            .cloned();
        let kind = if is_scratch(folder) {
            FolderKind::ScratchFolder
        } else {
            FolderKind::YourFolder
        };
        (folder, kind, repo, folder.as_path())
    });
    let arms_worktrees = file.arms.iter().filter_map(|arm| {
        let worktree = &arm.worktree()?.worktree;
        let trusted_as = file.folder_of(&arm.repo).unwrap_or(worktree);
        let repo = Some(arm.repo.clone());
        Some((worktree, FolderKind::ArmsWorktree, repo, trusted_as))
    });
    your_folders
        .chain(arms_worktrees)
        .filter_map(|(folder, kind, repo, trusted_as)| {
            Some(Place {
                folder: folder.clone(),
                real_folder: fs::canonicalize(folder).ok()?,
                kind,
                repo,
                trusted_as: trusted_as.to_path_buf(),
                session_folders: file.folders.clone(),
            })
        })
        .collect()
}

pub(super) fn real_file(path: &Path) -> Option<PathBuf> {
    let is_plain = path.is_absolute()
        && path
            .components()
            .all(|part| !matches!(part, Component::ParentDir));
    if !is_plain {
        return None;
    }
    fs::canonicalize(path).ok().or_else(|| {
        let folder = fs::canonicalize(path.parent()?).ok()?;
        (!path.is_symlink()).then(|| folder.join(path.file_name().unwrap_or_default()))
    })
}

fn real_or_same(folder: &Path) -> PathBuf {
    fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use tako_protocol::agent::PermissionMode;
    use tako_protocol::arm::ArmId;
    use tako_protocol::session::SessionRepo;
    use tako_protocol::types::SessionId;

    use super::*;
    use crate::arms::place;
    use crate::sessions::file::ArmRecord;
    use crate::worktrees::Worktree;

    struct Setup {
        _folder: tempfile::TempDir,
        root: PathBuf,
        file: SessionFile,
    }

    fn arm(worktree: &Path) -> ArmRecord {
        ArmRecord {
            arm: ArmId("writer-1".to_string()),
            agent: "claude-code".to_string(),
            agent_session: None,
            old_thread: None,
            repo: repo(),
            place: Some(place::Place::Worktree(Worktree {
                worktree: worktree.to_path_buf(),
                branch: "tako/1/writer-1".to_string(),
                base: "HEAD".to_string(),
                base_branch: None,
            })),
            merged_at: None,
            context: None,
            knowledge: None,
            queue: Vec::new(),
            model: None,
            failure: None,
            attached: None,
            before_cli: None,
            limits: None,
            rules: None,
        }
    }

    fn repo() -> RepoId {
        RepoId("git.example.com/acme/api".to_string())
    }

    fn setup() -> Setup {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("home");
        for inside in [
            "api/web",
            "worktrees/api/1/writer-1",
            "worktrees/api/2/writer-2",
            "other",
        ] {
            fs::create_dir_all(root.join(inside)).unwrap();
            fs::write(root.join(inside).join("a.rs"), "").unwrap();
        }
        let your_folder = root.join("api");
        let mut file = SessionFile::new(
            SessionId("1".to_string()),
            PermissionMode::Ask,
            vec![your_folder.clone()],
        );
        file.repos.push(SessionRepo {
            repo: repo(),
            folder: your_folder,
        });
        file.arms.push(arm(&root.join("worktrees/api/1/writer-1")));
        Setup {
            _folder: folder,
            root,
            file,
        }
    }

    impl Setup {
        fn place(&self, path: &str) -> Option<Place> {
            Place::of(&self.file, &self.root, &self.root.join(path)).map(|(place, _)| place)
        }
    }

    #[test]
    fn a_file_in_your_folder_belongs_to_it() {
        let setup = setup();
        let place = setup.place("api/web/a.rs").unwrap();
        assert_eq!(place.folder, setup.root.join("api"));
        assert_eq!(place.kind, FolderKind::YourFolder);
        assert_eq!(place.repo, Some(repo()));
    }

    #[test]
    fn every_scratch_folder_shares_one_choice() {
        let mut setup = setup();
        let session = setup.file.session.clone();
        let folder = scratch::make(&setup.root, &session).unwrap();
        fs::write(folder.join("a.rs"), "").unwrap();
        setup.file.folders.push(folder.clone());
        let id = RepoId("folder/9f2c".to_string());
        let place = setup.place("scratch/1/a.rs").unwrap();
        assert_eq!(place.kind, FolderKind::YourFolder);
        assert_eq!(place.choice_is_kept_for(&id), id);
        setup.file.has_scratch_folder = true;
        let place = setup.place("scratch/1/a.rs").unwrap();
        assert_eq!(place.kind, FolderKind::ScratchFolder);
        assert_eq!(place.choice_is_kept_for(&id).0, "scratch");
    }

    #[test]
    fn a_link_in_place_of_the_scratch_folder_has_no_place() {
        let mut setup = setup();
        let folder = scratch::folder_of(&setup.root, &setup.file.session);
        fs::create_dir(folder.parent().unwrap()).unwrap();
        symlink(setup.root.join("other"), &folder).unwrap();
        setup.file.folders.push(folder);
        setup.file.has_scratch_folder = true;
        assert_eq!(setup.place("scratch/1/a.rs"), None);
    }

    #[test]
    fn a_file_in_an_arms_worktree_is_trusted_as_your_folder() {
        let setup = setup();
        let place = setup.place("worktrees/api/1/writer-1/a.rs").unwrap();
        assert_eq!(place.kind, FolderKind::ArmsWorktree);
        assert_eq!(place.trusted_as, setup.root.join("api"));
    }

    #[test]
    fn a_file_outside_the_session_has_no_place() {
        let setup = setup();
        for path in [
            "other/a.rs",
            "worktrees/api/2/writer-2/a.rs",
            "api/../other/a.rs",
            "api/gone/a.rs",
        ] {
            assert_eq!(setup.place(path), None, "{path}");
        }
        assert_eq!(
            Place::of(&setup.file, &setup.root, Path::new("api/a.rs")),
            None
        );
    }

    #[test]
    fn a_link_belongs_to_where_it_points() {
        let setup = setup();
        symlink(
            setup.root.join("other/a.rs"),
            setup.root.join("api/link.rs"),
        )
        .unwrap();
        symlink("gone.rs", setup.root.join("api/broken.rs")).unwrap();
        assert_eq!(setup.place("api/link.rs"), None);
        assert_eq!(setup.place("api/broken.rs"), None);
    }

    #[test]
    fn a_folder_that_holds_takos_home_doesnt_hold_other_sessions_worktrees() {
        let mut setup = setup();
        setup.file.folders.push(setup.root.clone());
        assert_eq!(setup.place("worktrees/api/2/writer-2/a.rs"), None);
        let own = setup.place("worktrees/api/1/writer-1/a.rs").unwrap();
        assert_eq!(own.kind, FolderKind::ArmsWorktree);
    }

    #[test]
    fn a_real_path_is_shown_as_the_session_knows_it() {
        let mut setup = setup();
        let linked = setup.root.join("linked");
        symlink(setup.root.join("api"), &linked).unwrap();
        setup.file.folders = vec![linked.clone()];
        let place = setup.place("linked/web/a.rs").unwrap();
        let real = place.real_folder.join("web/a.rs");
        assert_eq!(place.shown_path(&real), linked.join("web/a.rs"));
        let library = Path::new("/usr/lib/a.rs");
        assert_eq!(place.shown_path(library), library);
    }
}
