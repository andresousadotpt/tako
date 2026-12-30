use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use super::arm_config::{self, Read, Setting};
use super::arm_folders::{ArmFolders, Stamp, StartingSettings};
use super::git_folders::GitFolder;
use super::{Git, GitError};
use crate::scratch::ceiling::CEILING;
use crate::worktrees::WORKTREES;
use crate::worktrees::place::POINTS_TO;

const GIT_FOLDER: &str = ".git";
const CONFIG: &str = "config";
const SHARED_FOLDER: &str = "commondir";
const OTHER_REF_STORAGE: &str = "reftable";
const HEAD: &str = "HEAD";
const OBJECTS: &str = "objects";
const REFS: &str = "refs";
const OBJECTS_ELSEWHERE: &str = "GIT_OBJECT_DIRECTORY";
const LINE_ENDS: &[u8] = b"\n\r";

pub type Passed = Arc<Mutex<BTreeMap<PathBuf, Stamp>>>;
type Env = Vec<(&'static str, OsString)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    place: PathBuf,
    why: Why,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Why {
    Setting(String),
    ConfigIsNoFile,
    LeadsElsewhere,
    IsBare,
    CantRead(String),
    CantReadTheList(String),
}

enum Found {
    Bare(PathBuf),
    LeadsElsewhere(PathBuf),
    Repo {
        top: PathBuf,
        own: PathBuf,
        shared: PathBuf,
    },
}

pub fn check(
    git: &Git,
    folder: &Path,
    worktree: Option<&GitFolder>,
) -> Result<Option<Env>, GitError> {
    let arms = &git.arm_folders;
    if let Some(store) = git.store() {
        return check_a_store(git, &real(Path::new(store)));
    }
    if let Some(worktree) = worktree {
        return check_shared(git, &real(worktree.shared()));
    }
    if arms.is_empty().map_err(|error| no_list(arms, &error))? {
        return Ok(None);
    }
    let Ok(folder) = fs::canonicalize(folder) else {
        return Ok(None);
    };
    if !is_covered(arms, &folder)? {
        return check_where_no_arm_worked(git, &folder);
    }
    match nearest(git, &folder) {
        None => Ok(None),
        Some(Found::Bare(place)) => Err(refused(place, Why::IsBare)),
        Some(Found::LeadsElsewhere(place)) => Err(refused(place, Why::LeadsElsewhere)),
        Some(Found::Repo { top, own, shared }) => {
            check_config(git, &shared)?;
            Ok(Some(pinned(top, own, shared)))
        }
    }
}

pub fn list_before_the_first_arm(
    git: &Git,
    folders: &[PathBuf],
    known_repos: &[PathBuf],
) -> io::Result<()> {
    let folders = folders.iter().map(PathBuf::as_path);
    git.arm_folders.add_with(folders, |new| {
        let known = known_repos
            .iter()
            .filter_map(|repo| repo.canonicalize().ok());
        let inside = known.filter(|repo| new.iter().any(|folder| repo.starts_with(folder)));
        let all: BTreeSet<PathBuf> = new.iter().cloned().chain(inside).collect();
        all.iter()
            .filter_map(|folder| starting_settings(git, folder))
            .collect()
    })
}

fn starting_settings(git: &Git, folder: &Path) -> Option<StartingSettings> {
    let Some(Found::Repo { shared, .. }) = nearest(git, folder) else {
        return None;
    };
    if git.arm_folders.cover(&shared).unwrap_or(true) {
        return None;
    }
    let config = shared.join(CONFIG);
    let settings = match arm_config::read(git, &config) {
        Ok(Read::Settings(settings, _)) => settings,
        Ok(Read::NoFile | Read::NotAFile) => return None,
        Err(error) => {
            tracing::warn!(%error, "can't read the git settings of a repo before its first arm");
            return None;
        }
    };
    if !settings.iter().all(Setting::can_be_saved) {
        return None;
    }
    let is_unknown = |setting: &Setting| !setting.is_allowed();
    let settings: Vec<Setting> = settings.into_iter().filter(is_unknown).collect();
    (!settings.is_empty()).then_some(StartingSettings { config, settings })
}

fn check_a_store(git: &Git, store: &Path) -> Result<Option<Env>, GitError> {
    let shared = shared_folder_of(store);
    if shared != store && is_either_covered(git, store, &shared)? {
        return Err(refused(store.to_path_buf(), Why::LeadsElsewhere));
    }
    check_shared(git, &shared)
}

fn check_shared(git: &Git, shared: &Path) -> Result<Option<Env>, GitError> {
    if !is_covered(&git.arm_folders, shared)? {
        return Ok(None);
    }
    check_config(git, shared)?;
    Ok(Some(Env::new()))
}

fn check_where_no_arm_worked(git: &Git, folder: &Path) -> Result<Option<Env>, GitError> {
    for found in all_from(git, folder) {
        let own = match found {
            Found::Bare(own) | Found::Repo { own, .. } => own,
            Found::LeadsElsewhere(link) => {
                let Some(own) = follow(&link) else {
                    continue;
                };
                let shared = shared_folder_of(&own);
                if is_either_covered(git, &own, &shared)? {
                    return check_a_link(git, &link, own, shared).map(Some);
                }
                own
            }
        };
        if is_a_git_folder(git, &own) {
            return Ok(None);
        }
    }
    Ok(None)
}

fn check_a_link(git: &Git, link: &Path, own: PathBuf, shared: PathBuf) -> Result<Env, GitError> {
    let above = own.parent().filter(|above| above.ends_with(WORKTREES));
    let is_a_worktree = above.and_then(Path::parent) == Some(shared.as_path());
    if own != shared && !is_a_worktree {
        return Err(refused(own, Why::LeadsElsewhere));
    }
    check_config(git, &shared)?;
    let top = link.parent().unwrap_or(link).to_path_buf();
    Ok(pinned(top, own, shared))
}

fn pinned(top: PathBuf, own: PathBuf, shared: PathBuf) -> Env {
    vec![
        ("GIT_DIR", own.into()),
        ("GIT_COMMON_DIR", shared.into()),
        ("GIT_WORK_TREE", top.into()),
    ]
}

fn nearest(git: &Git, folder: &Path) -> Option<Found> {
    all_from(git, folder).next()
}

fn all_from(git: &Git, folder: &Path) -> impl Iterator<Item = Found> {
    let ceilings = ceilings(git);
    folder
        .ancestors()
        .take_while(move |top| *top == folder || !ceilings.iter().any(|ceiling| ceiling == top))
        .flat_map(move |top| [inside(top), itself(git, top)])
        .flatten()
}

fn inside(top: &Path) -> Option<Found> {
    let git_folder = top.join(GIT_FOLDER);
    let found = fs::symlink_metadata(&git_folder).ok()?;
    Some(if found.is_dir() {
        repo_in(top, git_folder)
    } else {
        Found::LeadsElsewhere(git_folder)
    })
}

fn itself(git: &Git, folder: &Path) -> Option<Found> {
    let place = || folder.to_path_buf();
    is_a_git_folder(git, folder).then(|| match folder.parent() {
        Some(top) if folder.ends_with(GIT_FOLDER) => repo_in(top, place()),
        _ if has(folder, SHARED_FOLDER) => Found::LeadsElsewhere(place()),
        _ => Found::Bare(place()),
    })
}

fn repo_in(top: &Path, git_folder: PathBuf) -> Found {
    if has(&git_folder, SHARED_FOLDER) {
        return Found::LeadsElsewhere(git_folder);
    }
    Found::Repo {
        top: top.to_path_buf(),
        own: git_folder.clone(),
        shared: git_folder,
    }
}

fn is_a_git_folder(git: &Git, folder: &Path) -> bool {
    let has_objects = has(folder, OBJECTS) || git.own_value(OBJECTS_ELSEWHERE).is_some();
    let has_its_own_data = has_objects && has(folder, REFS);
    has(folder, HEAD) && (has_its_own_data || has(folder, SHARED_FOLDER))
}

fn has(folder: &Path, name: &str) -> bool {
    folder.join(name).symlink_metadata().is_ok()
}

fn ceilings(git: &Git) -> Vec<PathBuf> {
    let own = git.own_value(CEILING).map(OsStr::to_os_string);
    let all = own.or_else(|| env::var_os(CEILING)).unwrap_or_default();
    env::split_paths(&all).map(|one| real(&one)).collect()
}

fn follow(link: &Path) -> Option<PathBuf> {
    if fs::metadata(link).ok()?.is_dir() {
        return fs::canonicalize(link).ok();
    }
    let text = fs::read(link).ok()?;
    let to = text
        .strip_prefix(POINTS_TO.as_bytes())?
        .strip_prefix(b" ")?;
    fs::canonicalize(link.parent()?.join(path_in(to))).ok()
}

fn shared_folder_of(own: &Path) -> PathBuf {
    let shared = fs::read(own.join(SHARED_FOLDER))
        .ok()
        .map(|text| own.join(path_in(&text)));
    real(&shared.unwrap_or_else(|| own.to_path_buf()))
}

fn path_in(text: &[u8]) -> &Path {
    let is_part_of_it = |byte: &u8| !LINE_ENDS.contains(byte);
    let end = text
        .iter()
        .rposition(is_part_of_it)
        .map_or(0, |last| last + 1);
    Path::new(OsStr::from_bytes(&text[..end]))
}

fn check_config(git: &Git, shared: &Path) -> Result<(), GitError> {
    let config = shared.join(CONFIG);
    let cant_read = |error: GitError| refused(config.clone(), Why::CantRead(error.to_string()));
    let passed = || git.passed.lock().unwrap_or_else(PoisonError::into_inner);
    if let Ok(stamp) = arm_config::stamp_of(&config).map_err(cant_read)?
        && passed().get(&config) == Some(&stamp)
    {
        return Ok(());
    }
    let (settings, stamp) = match arm_config::read(git, &config).map_err(cant_read)? {
        Read::NoFile => return Ok(()),
        Read::NotAFile => return Err(refused(config, Why::ConfigIsNoFile)),
        Read::Settings(settings, stamp) => (settings, stamp),
    };
    let arms = &git.arm_folders;
    for setting in settings.iter().filter(|setting| !setting.is_allowed()) {
        let was_there = arms.is_a_starting_setting(&config, setting);
        if !was_there.map_err(|error| no_list(arms, &error))? {
            return Err(refused(config, Why::Setting(setting.to_string())));
        }
    }
    if stamp.is_settled() {
        passed().insert(config, stamp);
    }
    Ok(())
}

fn is_either_covered(git: &Git, own: &Path, shared: &Path) -> Result<bool, GitError> {
    let arms = &git.arm_folders;
    Ok(is_covered(arms, own)? || is_covered(arms, shared)?)
}

fn is_covered(arms: &ArmFolders, real: &Path) -> Result<bool, GitError> {
    arms.cover(real).map_err(|error| no_list(arms, &error))
}

fn no_list(arms: &ArmFolders, error: &io::Error) -> GitError {
    refused(arms.file(), Why::CantReadTheList(error.to_string()))
}

fn refused(place: PathBuf, why: Why) -> GitError {
    GitError::Refused(Refusal { place, why })
}

fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

impl Refusal {
    pub fn is_before_the_first_commit(&self) -> bool {
        match self.why {
            Why::Setting(_) | Why::ConfigIsNoFile | Why::CantRead(_) => {
                self.place.parent().is_some_and(has_no_commit)
            }
            Why::LeadsElsewhere | Why::IsBare | Why::CantReadTheList(_) => false,
        }
    }
}

fn has_no_commit(git_folder: &Path) -> bool {
    let read = |name: &str| fs::read_to_string(git_folder.join(name)).unwrap_or_default();
    let head = read(HEAD);
    let Some(branch) = head.trim().strip_prefix("ref: refs/heads/") else {
        return false;
    };
    let name = format!("refs/heads/{branch}");
    let is_packed = read("packed-refs").lines().any(|line| {
        line.split_once(' ')
            .is_some_and(|(_, packed)| packed == name)
    });
    !is_packed && !has(git_folder, OTHER_REF_STORAGE) && !has(git_folder, &name)
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let place = self.place.display();
        match &self.why {
            Why::Setting(name) => write!(
                formatter,
                "tako runs no git in this repo, because an arm could have changed its settings. {place} sets {name}, and tako doesn't know if you did that. If you didn't, remove {name} from that file. If you did, move it to your own git config. Then try again."
            ),
            Why::ConfigIsNoFile => write!(
                formatter,
                "tako runs no git in this repo, because an arm could have changed its settings. {place} isn't a normal file. Replace it with one, then try again."
            ),
            Why::LeadsElsewhere => write!(
                formatter,
                "tako runs no git here, because an arm could have changed which repo this is. {place} leads to another folder. Open the folder that holds the repo's own .git folder."
            ),
            Why::IsBare => write!(
                formatter,
                "tako runs no git here, because an arm could have made this repo. {place} is a git repo with no files of its own. Open a clone of it."
            ),
            Why::CantRead(error) => write!(
                formatter,
                "tako runs no git in this repo, because an arm could have changed its settings, and tako can't read {place}: {error}"
            ),
            Why::CantReadTheList(error) => write!(
                formatter,
                "tako runs no git now, because it can't read {place}, its list of the folders where arms work: {error}. Fix that file, then try again."
            ),
        }
    }
}

#[cfg(test)]
mod tests;
