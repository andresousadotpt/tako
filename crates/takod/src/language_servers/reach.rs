use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tako_protocol::language_server::Language;

use super::choices::FolderKind;
use super::place::Place;
use super::program_files::{self, CARGO_FOLDER, Found, files_read_from_above, folders_above};
use crate::daemon::Daemon;
use crate::git::Git;
use crate::worktrees::WORKTREES;

const NEVER_A_TOP_FOLDER: [&str; 3] = ["Documents", "Desktop", "Downloads"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    pub folder: PathBuf,
    pub top_folder: PathBuf,
    session_folders: Vec<PathBuf>,
    your_home: Option<PathBuf>,
    only: Option<Vec<PathBuf>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    pub every_folder_in: Option<PathBuf>,
    pub single_folders: Vec<PathBuf>,
    pub above_the_top_folder: Vec<PathBuf>,
}

impl Reach {
    pub fn of(
        git: &Git,
        your_home: Option<&Path>,
        place: &Place,
        open_files: Vec<PathBuf>,
    ) -> io::Result<Reach> {
        let folder = place.real_folder.clone();
        let your_home = your_home.and_then(|home| fs::canonicalize(home).ok());
        let is_too_big = your_home
            .as_ref()
            .is_some_and(|home| holds_too_much(&folder, home));
        Ok(Reach {
            top_folder: if is_too_big {
                folder.clone()
            } else {
                top_folder(git, place)?
            },
            folder,
            session_folders: place.session_folders.clone(),
            your_home,
            only: is_too_big.then_some(open_files),
        })
    }

    pub fn now(daemon: &Daemon, place: &Place, language: Language) -> io::Result<Reach> {
        let config = daemon.config();
        let open_files = daemon
            .language_servers()
            .open_files(&place.real_folder, language);
        let your_home = config.agent_env.user_home.as_deref();
        let git = Git::new(&config.git, &config.home);
        Reach::of(&git, your_home, place, open_files)
    }

    #[cfg(test)]
    pub fn in_a_test(folder: &Path, only: Option<Vec<PathBuf>>) -> Reach {
        Reach {
            folder: folder.to_path_buf(),
            top_folder: folder.to_path_buf(),
            session_folders: Vec::new(),
            your_home: None,
            only,
        }
    }

    pub fn covers(&self, file: &Path) -> bool {
        let Some(files) = &self.only else {
            return true;
        };
        let known = self.folders_of(files);
        let needed = self.folders_of(&[file.to_path_buf()]);
        needed.iter().all(|folder| known.contains(folder))
    }

    pub fn has_only_open_files(&self) -> bool {
        self.only.is_some()
    }

    pub fn scan(&self) -> io::Result<Found> {
        match &self.only {
            None => program_files::scan(
                &self.top_folder,
                &self.folder,
                &self.folders_above_the_top_one(),
            ),
            Some(files) => program_files::scan_only(
                &self.folder,
                &self.folders_of(files),
                self.holds_your_home(&self.folder),
            ),
        }
    }

    pub fn watched(&self) -> Watched {
        match &self.only {
            None => Watched {
                every_folder_in: Some(self.folder.clone()),
                single_folders: folders_above(&self.top_folder, &self.folder)
                    .map(Path::to_path_buf)
                    .collect(),
                above_the_top_folder: self.places_of_files_above(),
            },
            Some(files) => Watched {
                every_folder_in: None,
                single_folders: self.folders_of(files),
                above_the_top_folder: Vec::new(),
            },
        }
    }

    pub fn missing_files_above(&self) -> Vec<PathBuf> {
        let (_, missing) = self.files_above();
        missing
    }

    fn places_of_files_above(&self) -> Vec<PathBuf> {
        let (there, _) = self.files_above();
        let places: BTreeSet<PathBuf> = there
            .iter()
            .flat_map(|file| {
                let cargo_folder = file
                    .parent()
                    .filter(|folder| folder.ends_with(CARGO_FOLDER));
                [
                    cargo_folder.map(Path::to_path_buf),
                    fs::canonicalize(file).ok(),
                ]
            })
            .flatten()
            .collect();
        places.into_iter().collect()
    }

    fn files_above(&self) -> (Vec<PathBuf>, Vec<PathBuf>) {
        self.folders_above_the_top_one()
            .iter()
            .flat_map(|folder| files_read_from_above(folder))
            .partition(|file| file.is_symlink() || file.exists())
    }

    fn folders_above_the_top_one(&self) -> Vec<PathBuf> {
        if self.has_only_open_files() {
            return Vec::new();
        }
        self.top_folder
            .ancestors()
            .skip(1)
            .take_while(|folder| !self.holds_your_home(folder))
            .map(Path::to_path_buf)
            .collect()
    }

    pub fn repo_folders(&self, takos_home: &Path) -> Vec<PathBuf> {
        let mut folders = self.session_folders.clone();
        folders.retain(|folder| {
            let real = fs::canonicalize(folder);
            !real.is_ok_and(|real| self.holds_your_home(&real))
        });
        folders.push(takos_home.join(WORKTREES));
        folders.extend(self.only.iter().flat_map(|files| self.folders_of(files)));
        folders
    }

    fn folders_of(&self, files: &[PathBuf]) -> Vec<PathBuf> {
        let folders: BTreeSet<PathBuf> = files
            .iter()
            .flat_map(|file| folders_above(&self.folder, file))
            .filter(|folder| !self.holds_your_home(folder))
            .map(Path::to_path_buf)
            .collect();
        folders.into_iter().collect()
    }

    fn holds_your_home(&self, folder: &Path) -> bool {
        self.your_home
            .as_ref()
            .is_some_and(|home| home.starts_with(folder))
    }
}

fn holds_too_much(folder: &Path, your_home: &Path) -> bool {
    your_home.starts_with(folder)
        || NEVER_A_TOP_FOLDER
            .iter()
            .any(|name| folder == your_home.join(name))
}

fn top_folder(git: &Git, place: &Place) -> io::Result<PathBuf> {
    let has_repo = place.repo.as_ref().is_some_and(|repo| !repo.is_a_folder());
    if place.kind == FolderKind::ArmsWorktree || !has_repo {
        return Ok(place.real_folder.clone());
    }
    let top = git
        .read_line(&place.real_folder, &["rev-parse", "--show-toplevel"])
        .map_err(|error| io::Error::other(error.to_string()))?;
    fs::canonicalize(top)
}

#[cfg(test)]
mod tests {
    use tako_protocol::storage::RepoId;

    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    struct Mac {
        _folder: tempfile::TempDir,
        home: PathBuf,
    }

    fn mac() -> Mac {
        let folder = tempfile::tempdir().unwrap();
        let home = fs::canonicalize(folder.path()).unwrap().join("example");
        for inside in ["Downloads/course/week-1", "course"] {
            fs::create_dir_all(home.join(inside)).unwrap();
        }
        Mac {
            _folder: folder,
            home,
        }
    }

    fn place(folder: &Path, repo: &str) -> Place {
        Place {
            folder: folder.to_path_buf(),
            real_folder: fs::canonicalize(folder).unwrap(),
            kind: FolderKind::YourFolder,
            repo: Some(RepoId(repo.to_string())),
            trusted_as: folder.to_path_buf(),
            session_folders: vec![folder.to_path_buf()],
        }
    }

    impl Mac {
        fn reach(&self, folder: &str, files: &[&str]) -> Reach {
            let files = files.iter().map(|file| self.home.join(file)).collect();
            let place = place(&self.home.join(folder), "folder/9f2c");
            Reach::of(&test_repo::git(), Some(&self.home), &place, files).unwrap()
        }

        fn found(&self, reach: &Reach) -> Vec<String> {
            reach.scan().unwrap().files.into_keys().collect()
        }
    }

    #[test]
    fn a_plain_folder_is_its_own_top_folder() {
        let mac = mac();
        let reach = mac.reach("course", &[]);
        assert_eq!(reach.top_folder, mac.home.join("course"));
        assert!(!reach.has_only_open_files());
    }

    #[test]
    fn a_folder_in_a_repo_has_the_repos_top_folder() {
        let repo = TestRepo::with_a_commit();
        repo.write("api/a.rs", "");
        let place = place(&repo.path().join("api"), "local/9f2c");
        let reach = Reach::of(&test_repo::git(), None, &place, Vec::new()).unwrap();
        assert_eq!(reach.top_folder, fs::canonicalize(repo.path()).unwrap());
        let single_folders = reach.watched().single_folders;
        assert_eq!(single_folders, [reach.top_folder]);
    }

    #[test]
    fn your_home_and_its_big_folders_give_only_the_open_files() {
        let mac = mac();
        for folder in ["", "..", "Downloads"] {
            let reach = mac.reach(folder, &[]);
            assert!(reach.has_only_open_files(), "{folder}");
            assert_eq!(reach.watched().every_folder_in, None);
        }
        assert!(!mac.reach("Downloads/course", &[]).has_only_open_files());
    }

    #[test]
    fn only_program_files_on_the_way_to_an_open_file_count() {
        let mac = mac();
        for inside in ["Downloads", "Downloads/course", "course"] {
            fs::write(mac.home.join(inside).join("rust-toolchain"), "stable").unwrap();
        }
        let file = "Downloads/course/week-1/a.rs";
        let in_downloads = mac.reach("Downloads", &[file]);
        assert_eq!(
            mac.found(&in_downloads),
            ["course/rust-toolchain", "rust-toolchain"]
        );
        fs::write(mac.home.join("rust-toolchain"), "stable").unwrap();
        let in_home = mac.reach("", &[file]);
        assert_eq!(
            mac.found(&in_home),
            [
                "Downloads/course/rust-toolchain",
                "Downloads/rust-toolchain"
            ]
        );
    }

    #[test]
    fn cargos_files_in_each_folder_above_count_up_to_your_home() {
        let mac = mac();
        let config = ".cargo/config.toml";
        for inside in ["", "Downloads", "Downloads/course"] {
            let folder = mac.home.join(inside);
            fs::create_dir(folder.join(".cargo")).unwrap();
            fs::write(folder.join(config), "").unwrap();
        }
        let reach = mac.reach("Downloads/course/week-1", &[]);
        let there = ["Downloads", "Downloads/course"].map(|inside| mac.home.join(inside));
        let configs = there.clone().map(|folder| folder.join(config));
        let shown = configs.clone().map(|path| path.display().to_string());
        assert_eq!(mac.found(&reach), shown);
        let watched = reach.watched().above_the_top_folder;
        for (folder, config) in there.iter().zip(&configs) {
            assert!(watched.contains(&folder.join(".cargo")));
            assert!(watched.contains(config));
        }
        let missing = reach.missing_files_above();
        assert_eq!(missing.len(), 6);
        assert!(missing.contains(&mac.home.join("Downloads/.cargo/config")));
        assert!(!missing.contains(&configs[0]));
    }

    #[test]
    fn a_program_in_your_home_isnt_from_the_repo() {
        let mac = mac();
        let downloads = mac.home.join("Downloads");
        fs::write(
            downloads.join("rust-toolchain.toml"),
            "[toolchain]\npath = \"tools\"",
        )
        .unwrap();
        let reach = mac.reach("", &["Downloads/a.rs"]);
        let folders = reach.repo_folders(Path::new("/takos/home"));
        assert_eq!(folders, [Path::new("/takos/home/worktrees"), &downloads]);
        assert!(reach.scan().unwrap().needs_repo_code(&folders).is_some());
    }
}
