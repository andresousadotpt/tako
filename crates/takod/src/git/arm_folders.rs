use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use blake3::Hash;
use serde::{Deserialize, Serialize};

use super::arm_config::Setting;
use crate::atomic;
use crate::sessions::SESSIONS;
use crate::worktrees::WORKTREES;
use crate::yaml;

pub const FILE: &str = "arm-folders.yaml";
const ONLY_TAKOD_WRITES_THERE: [&str; 2] = [SESSIONS, WORKTREES];
const SETTLED_AFTER: Duration = Duration::from_secs(2);

static ONE_CHANGE_AT_A_TIME: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone)]
pub struct ArmFolders {
    home: PathBuf,
    last_read: Arc<Mutex<Option<(Stamp, List)>>>,
}

type List = Arc<Saved>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    folders: BTreeSet<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    settings: BTreeMap<PathBuf, BTreeSet<String>>,
}

#[derive(Debug)]
pub struct StartingSettings {
    pub config: PathBuf,
    pub settings: Vec<Setting>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl ArmFolders {
    pub fn in_home(home: &Path) -> ArmFolders {
        ArmFolders {
            home: home.to_path_buf(),
            last_read: Arc::default(),
        }
    }

    pub fn file(&self) -> PathBuf {
        self.home.join(FILE)
    }

    pub fn add<'a>(&self, folders: impl IntoIterator<Item = &'a Path>) -> io::Result<()> {
        self.add_with(folders, |_| Vec::new())
    }

    pub fn add_with<'a>(
        &self,
        folders: impl IntoIterator<Item = &'a Path>,
        settings_in: impl FnOnce(&[PathBuf]) -> Vec<StartingSettings>,
    ) -> io::Result<()> {
        let folders: Vec<PathBuf> = folders.into_iter().map(real).collect::<io::Result<_>>()?;
        let _one = ONE_CHANGE_AT_A_TIME
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut saved = Saved::clone(&*self.read()?);
        let is_new = |folder: &PathBuf| !saved.folders.contains(folder);
        let new: Vec<PathBuf> = folders.into_iter().filter(is_new).collect();
        if new.is_empty() {
            return Ok(());
        }
        let mut no_arm_yet = Vec::new();
        for folder in &new {
            if !self.cover(folder)? {
                no_arm_yet.push(folder.clone());
            }
        }
        for starting in settings_in(&no_arm_yet) {
            saved.keep(starting)?;
        }
        saved.folders.extend(new);
        let text = serde_saphyr::to_string(&saved).map_err(io::Error::other)?;
        atomic::replace_file(&self.file(), text.as_bytes())
    }

    pub fn is_empty(&self) -> io::Result<bool> {
        self.read().map(|saved| saved.folders.is_empty())
    }

    pub fn cover(&self, real: &Path) -> io::Result<bool> {
        let home = fs::canonicalize(&self.home).unwrap_or_else(|_| self.home.clone());
        let is_takods = ONLY_TAKOD_WRITES_THERE
            .iter()
            .any(|name| real.starts_with(home.join(name)));
        if is_takods {
            return Ok(false);
        }
        let saved = self.read()?;
        Ok(saved.folders.iter().any(|folder| real.starts_with(folder)))
    }

    pub fn is_a_starting_setting(&self, config: &Path, setting: &Setting) -> io::Result<bool> {
        let saved = self.read()?;
        let Some(hashes) = saved.settings.get(config) else {
            return Ok(false);
        };
        let key = saved.key()?;
        Ok(key.is_some_and(|key| hashes.contains(&setting.hash(&key))))
    }

    fn read(&self) -> io::Result<List> {
        let file = self.file();
        let stamp = match fs::metadata(&file) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(List::default()),
            found => Stamp::from(&found?),
        };
        let mut last_read = self
            .last_read
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((_, saved)) = last_read.as_ref().filter(|(last, _)| *last == stamp) {
            return Ok(Arc::clone(saved));
        }
        let text = fs::read_to_string(&file)?;
        let saved: Saved =
            yaml::parse(&file, &text).map_err(|error| io::Error::other(error.message))?;
        let saved = Arc::new(saved);
        *last_read = stamp.is_settled().then(|| (stamp, Arc::clone(&saved)));
        Ok(saved)
    }
}

impl Saved {
    fn keep(&mut self, starting: StartingSettings) -> io::Result<()> {
        if self.settings.contains_key(&starting.config) {
            return Ok(());
        }
        let key = match self.key()? {
            Some(key) => key,
            None => new_key()?,
        };
        self.key = Some(key.to_hex().to_string());
        let hashes = starting.settings.iter().map(|setting| setting.hash(&key));
        self.settings.insert(starting.config, hashes.collect());
        Ok(())
    }

    fn key(&self) -> io::Result<Option<Hash>> {
        let key = self.key.as_ref().map(Hash::from_hex);
        key.transpose().map_err(io::Error::other)
    }
}

fn new_key() -> io::Result<Hash> {
    let mut bytes = [0; blake3::KEY_LEN];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(Hash::from_bytes(bytes))
}

impl From<&fs::Metadata> for Stamp {
    fn from(found: &fs::Metadata) -> Stamp {
        Stamp {
            device: found.dev(),
            inode: found.ino(),
            size: found.size(),
            modified: (found.mtime(), found.mtime_nsec()),
            changed: (found.ctime(), found.ctime_nsec()),
        }
    }
}

impl Stamp {
    pub fn is_settled(&self) -> bool {
        let seconds = u64::try_from(self.changed.0).unwrap_or_default();
        let changed = UNIX_EPOCH + Duration::from_secs(seconds);
        SystemTime::now()
            .duration_since(changed)
            .is_ok_and(|since| since > SETTLED_AFTER)
    }
}

fn real(folder: &Path) -> io::Result<PathBuf> {
    match folder.canonicalize() {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            match (folder.parent(), folder.file_name()) {
                (Some(parent), Some(name)) => Ok(real(parent)?.join(name)),
                _ => Err(error),
            }
        }
        found => found,
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    struct Home {
        folder: tempfile::TempDir,
        yours: tempfile::TempDir,
    }

    impl Home {
        fn new() -> Home {
            Home {
                folder: tempfile::tempdir().unwrap(),
                yours: tempfile::tempdir().unwrap(),
            }
        }

        fn list(&self) -> ArmFolders {
            ArmFolders::in_home(self.folder.path())
        }

        fn yours(&self, name: &str) -> PathBuf {
            let folder = self.yours.path().canonicalize().unwrap().join(name);
            fs::create_dir_all(&folder).unwrap();
            folder
        }
    }

    #[test]
    fn a_folder_on_the_list_covers_what_it_holds_and_nothing_else() {
        let home = Home::new();
        let (course, other) = (home.yours("course"), home.yours("course-2"));
        assert!(home.list().is_empty().unwrap());
        home.list().add([course.as_path()]).unwrap();
        let list = home.list();
        assert!(list.cover(&course).unwrap());
        assert!(list.cover(&course.join("week-1/.git")).unwrap());
        assert!(!list.cover(&other).unwrap());
        assert!(!list.cover(home.yours.path()).unwrap());
    }

    #[test]
    fn the_list_holds_real_paths() {
        let home = Home::new();
        let (real, link) = (home.yours("course"), home.yours("links").join("course"));
        symlink(&real, &link).unwrap();
        home.list().add([link.as_path()]).unwrap();
        assert!(home.list().cover(&real).unwrap());
    }

    #[test]
    fn a_folder_that_isnt_there_yet_counts_once_it_is() {
        let home = Home::new();
        let parent = home.yours("saved");
        home.list().add([parent.join("new").as_path()]).unwrap();
        let folder = home.yours("saved/new");
        assert!(home.list().cover(&folder).unwrap());
        assert!(!home.list().cover(&parent).unwrap());
    }

    #[test]
    fn a_change_of_the_list_counts_at_once() {
        let home = Home::new();
        let (one, two) = (home.yours("one"), home.yours("two"));
        let list = home.list();
        list.add([one.as_path()]).unwrap();
        assert!(!list.cover(&two).unwrap());
        home.list().add([two.as_path()]).unwrap();
        assert!(list.cover(&one).unwrap());
        assert!(list.cover(&two).unwrap());
    }

    #[test]
    fn files_only_takod_writes_are_never_covered() {
        let home = Home::new();
        let tako = home.folder.path().canonicalize().unwrap();
        home.list().add([tako.parent().unwrap()]).unwrap();
        let list = home.list();
        assert!(!list.cover(&tako.join("worktrees/local/a/s/w-1")).unwrap());
        assert!(!list.cover(&tako.join("sessions/s/copies/a")).unwrap());
        assert!(list.cover(&tako.join("scratch/s")).unwrap());
    }

    #[test]
    fn a_list_that_cant_be_read_is_an_error_and_stays_as_it_is() {
        let home = Home::new();
        let course = home.yours("course");
        let broken = "folders: [";
        fs::write(home.list().file(), broken).unwrap();
        assert!(home.list().is_empty().is_err());
        assert!(home.list().cover(&course).is_err());
        assert!(home.list().add([course.as_path()]).is_err());
        assert_eq!(fs::read_to_string(home.list().file()).unwrap(), broken);
    }
}
