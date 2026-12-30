use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use super::changes::SUBMODULE_MODE;
use super::fields::Fields;
use super::{Extra, Git, GitError};

const LIST: [&str; 3] = ["ls-files", "--stage", "-z"];
const GIT_DIR: [&str; 2] = ["rev-parse", "--absolute-git-dir"];
const MODULES: &str = "modules";
const RECORDED: [&str; 10] = [
    "log",
    "--ignore-missing",
    "--no-show-signature",
    "--format=",
    "--raw",
    "--no-abbrev",
    "--no-renames",
    "--ignore-submodules=none",
    "-m",
    "-z",
];
const NOT_PUSHED: [&str; 6] = [
    "rev-list",
    "--ignore-missing",
    "--all",
    "--stdin",
    "--not",
    "--remotes",
];
const EVERYTHING_NOT_PUSHED: [&str; 3] = ["--all", "--not", "--remotes"];

pub struct Parent<'a> {
    pub folder: &'a Path,
    pub git_dir: PathBuf,
    pub tips: Vec<String>,
    pub base: &'a str,
    pub checked_out: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotPushed {
    pub path: String,
    pub commits: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Submodule {
    path: String,
    git_dir: PathBuf,
}

pub fn checked_out(git: &Git, worktree: &Path) -> Result<Vec<String>, GitError> {
    let mut paths = BTreeSet::new();
    add_checked_out(git, worktree, "", &mut paths)?;
    Ok(paths.into_iter().collect())
}

fn add_checked_out(
    git: &Git,
    worktree: &Path,
    parent: &str,
    paths: &mut BTreeSet<String>,
) -> Result<(), GitError> {
    let folder = worktree.join(parent);
    for gitlink in gitlinks(git, &folder)? {
        let path = below(parent, &gitlink.path);
        if gitlink.is_checked_out_in(&folder)? && paths.insert(path.clone()) {
            add_checked_out(&git.for_a_submodule(), worktree, &path, paths)?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gitlink {
    pub path: String,
    pub commit: String,
}

pub fn gitlinks(git: &Git, folder: &Path) -> Result<Vec<Gitlink>, GitError> {
    let printed = git.read(folder, &LIST)?;
    let mut gitlinks: Vec<Gitlink> = Fields::new(&printed)
        .filter_map(|line| Gitlink::of(&line))
        .collect();
    gitlinks.dedup_by(|one, other| one.path == other.path);
    Ok(gitlinks)
}

impl Gitlink {
    fn of(line: &str) -> Option<Gitlink> {
        let (columns, path) = line.split_once('\t')?;
        let mut columns = columns.split(' ');
        let (mode, commit) = (columns.next()?, columns.next()?);
        (mode == SUBMODULE_MODE).then(|| Gitlink {
            path: path.to_string(),
            commit: commit.to_string(),
        })
    }

    pub fn is_checked_out_in(&self, folder: &Path) -> Result<bool, GitError> {
        if !has_no_link(folder, Path::new(&self.path)).map_err(GitError::Files)? {
            return Ok(false);
        }
        let pointer = folder.join(&self.path).join(".git");
        pointer.try_exists().map_err(GitError::Files)
    }
}

fn has_no_link(folder: &Path, inside: &Path) -> io::Result<bool> {
    let mut path = folder.to_path_buf();
    for part in inside.components() {
        path.push(part);
        let is_a_name = matches!(part, Component::Normal(_));
        if !is_a_name || !is_a_real_folder(&path)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn is_a_real_folder(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(false)
        }
        found => Ok(found?.is_dir()),
    }
}

fn below(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

pub fn git_dir(git: &Git, folder: &Path) -> Result<PathBuf, GitError> {
    git.read_line(folder, &GIT_DIR).map(PathBuf::from)
}

pub fn not_pushed(git: &Git, parent: &Parent) -> Result<Vec<NotPushed>, GitError> {
    let submodules = every_submodule(git, parent)?;
    if submodules.is_empty() {
        return Ok(Vec::new());
    }
    let recorded = recorded_commits(git, parent, &submodules)?;
    let mut found = Vec::new();
    for submodule in submodules {
        let commits = commits_not_pushed(git, &submodule.git_dir, &recorded)?;
        if !commits.is_empty() {
            found.push(NotPushed {
                path: submodule.path,
                commits,
            });
        }
    }
    found.sort_by(|one, other| one.path.cmp(&other.path));
    Ok(found)
}

fn every_submodule(git: &Git, parent: &Parent) -> Result<Vec<Submodule>, GitError> {
    let mut submodules: Vec<Submodule> = Vec::new();
    for path in parent.checked_out {
        let git_dir = git_dir(&git.for_a_submodule(), &parent.folder.join(path))?;
        add_if_new(&mut submodules, path.clone(), git_dir)?;
    }
    let mut stored = Vec::new();
    add_stored(&parent.git_dir.join(MODULES), "", &mut stored).map_err(GitError::Files)?;
    for submodule in &submodules {
        let nested = submodule.git_dir.join(MODULES);
        add_stored(&nested, &submodule.path, &mut stored).map_err(GitError::Files)?;
    }
    for submodule in stored {
        add_if_new(&mut submodules, submodule.path, submodule.git_dir)?;
    }
    Ok(submodules)
}

fn add_if_new(
    submodules: &mut Vec<Submodule>,
    path: String,
    git_dir: PathBuf,
) -> Result<(), GitError> {
    let git_dir = git_dir.canonicalize().map_err(GitError::Files)?;
    if submodules.iter().all(|known| known.git_dir != git_dir) {
        submodules.push(Submodule { path, git_dir });
    }
    Ok(())
}

fn add_stored(folder: &Path, name: &str, stored: &mut Vec<Submodule>) -> io::Result<()> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let git_dir = entry.path();
        let path = below(name, &entry.file_name().to_string_lossy());
        if is_git_dir(&git_dir)? {
            add_stored(&git_dir.join(MODULES), &path, stored)?;
            stored.push(Submodule { path, git_dir });
        } else {
            add_stored(&git_dir, &path, stored)?;
        }
    }
    Ok(())
}

fn is_git_dir(folder: &Path) -> io::Result<bool> {
    Ok(folder.join("HEAD").try_exists()? && folder.join("objects").try_exists()?)
}

fn recorded_commits(
    git: &Git,
    parent: &Parent,
    submodules: &[Submodule],
) -> Result<BTreeSet<String>, GitError> {
    let mut args = RECORDED.to_vec();
    args.extend(parent.tips.iter().map(String::as_str));
    args.extend(["--not", parent.base]);
    let mut commits = recorded_in(&git.read(parent.folder, &args)?);
    let args = [RECORDED.as_slice(), &EVERYTHING_NOT_PUSHED].concat();
    for submodule in submodules {
        let printed = read_git_dir(git, &submodule.git_dir, &args, None)?;
        commits.extend(recorded_in(&printed));
    }
    Ok(commits)
}

fn recorded_in(printed: &[u8]) -> BTreeSet<String> {
    Fields::new(printed)
        .filter_map(|field| {
            let mut columns = field.strip_prefix(':')?.split(' ').skip(1);
            let (mode, _, commit) = (columns.next()?, columns.next()?, columns.next()?);
            let is_commit = commit.bytes().all(|byte| byte.is_ascii_hexdigit());
            (mode == SUBMODULE_MODE && is_commit).then(|| commit.to_string())
        })
        .collect()
}

fn commits_not_pushed(
    git: &Git,
    git_dir: &Path,
    recorded: &BTreeSet<String>,
) -> Result<Vec<String>, GitError> {
    let input: String = recorded
        .iter()
        .map(|commit| format!("{commit}\n"))
        .collect();
    let printed = read_git_dir(git, git_dir, &NOT_PUSHED, Some(input.into_bytes()))?;
    let mut commits: Vec<String> = String::from_utf8_lossy(&printed)
        .lines()
        .map(str::to_string)
        .collect();
    commits.sort();
    Ok(commits)
}

fn read_git_dir(
    git: &Git,
    git_dir: &Path,
    args: &[&str],
    input: Option<Vec<u8>>,
) -> Result<Vec<u8>, GitError> {
    let extra = Extra {
        env: &[("GIT_WORK_TREE", OsStr::new("."))],
        input,
        ..Extra::default()
    };
    git.for_a_submodule().read_with(git_dir, args, extra)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};
    use crate::worktrees::test_worktree::set_mode;

    #[test]
    fn lists_only_the_submodules_on_disk() {
        let repo = TestRepo::with_a_submodule("libs/net");
        let git = test_repo::git();
        assert_eq!(checked_out(&git, repo.path()).unwrap(), ["libs/net"]);
        fs::remove_dir_all(repo.path().join("libs/net")).unwrap();
        assert!(checked_out(&git, repo.path()).unwrap().is_empty());
    }

    #[test]
    fn a_submodule_in_a_folder_that_cant_be_opened_is_an_error() {
        let repo = TestRepo::with_a_submodule("libs/net");
        let libs = repo.path().join("libs");
        set_mode(&libs, 0o000);
        let found = checked_out(&test_repo::git(), repo.path());
        set_mode(&libs, 0o755);
        let error = found.unwrap_err();
        assert!(error.to_string().contains("Permission denied"), "{error}");
    }

    #[test]
    fn a_file_in_place_of_the_folder_above_a_submodule_means_it_isnt_checked_out() {
        let repo = TestRepo::with_a_submodule("libs/net");
        fs::remove_dir_all(repo.path().join("libs")).unwrap();
        repo.write("libs", "a file\n");
        let found = checked_out(&test_repo::git(), repo.path()).unwrap();
        assert!(found.is_empty());
    }

    #[test]
    fn a_raw_line_gives_the_commit_of_a_submodule_and_of_nothing_else() {
        let (old, new) = ("a".repeat(40), "b".repeat(40));
        let printed = format!(
            ":160000 160000 {old} {new} M\0libs/net\0:100644 100644 {new} {old} M\0a.txt\0:000000 160000 {old} --all A\0x\0"
        );
        assert_eq!(recorded_in(printed.as_bytes()), BTreeSet::from([new]));
    }
}
