use std::ffi::OsStr;
use std::fs::{self, File, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

use ignore::{DirEntry, WalkBuilder};
pub use tako_protocol::worktree::WhyLeftOut;

use super::CantSave;
use super::scope::Scope;

const MB: u64 = 1024 * 1024;
const GIT_FOLDER: &str = ".git";
pub const NEVER_COPIED_FOLDERS: [&str; 4] = ["node_modules", "target", ".venv", "__pycache__"];
pub const NEVER_COPIED_FILE: &str = ".DS_Store";
const SECRET_NAMES: [&str; 2] = [".npmrc", ".netrc"];
const SECRET_STARTS: [&str; 4] = [".env", "id_rsa", "id_ed25519", "credentials"];
const SECRET_ENDS: [&str; 2] = [".pem", ".key"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub files: usize,
    pub bytes: u64,
    pub bytes_of_a_file: u64,
    pub deadline: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub path: PathBuf,
    pub why: WhyLeftOut,
}

#[derive(Debug)]
pub struct Listing<'a> {
    folder: &'a Path,
    limits: Limits,
    bytes: u64,
    pub scope: &'a Scope,
    pub copied: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub left_out: Vec<LeftOut>,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            files: 50_000,
            bytes: 1024 * MB,
            bytes_of_a_file: 10 * MB,
            deadline: None,
        }
    }
}

impl<'a> Listing<'a> {
    pub fn of(folder: &'a Path, limits: Limits, scope: &'a Scope) -> Result<Listing<'a>, CantSave> {
        fs::read_dir(folder)?;
        let mut listing = Listing {
            folder,
            limits,
            bytes: 0,
            scope,
            copied: Vec::new(),
            folders: Vec::new(),
            left_out: Vec::new(),
        };
        let (found, repos) = mpsc::channel();
        let (root, reached) = (folder.to_path_buf(), scope.clone());
        let entries = WalkBuilder::new(folder)
            .standard_filters(false)
            .git_ignore(true)
            .require_git(false)
            .follow_links(false)
            .filter_entry(move |entry| {
                if !reached.reaches(within(&root, entry.path())) {
                    return false;
                }
                if is_repo_of_its_own(entry) {
                    let _ = found.send(entry.path().to_path_buf());
                    return false;
                }
                !is_never_copied(entry)
            })
            .build();
        for entry in entries {
            listing.check_time()?;
            let looked_at = entry.and_then(|entry| Ok((entry.metadata()?, entry)));
            match looked_at {
                Ok((metadata, entry)) => listing.add(listing.within(entry.path()), &metadata)?,
                Err(error) => listing.add_unread(&error)?,
            }
        }
        for repo in repos {
            listing.leave_out(listing.within(&repo), WhyLeftOut::RepoOfItsOwn)?;
        }
        listing
            .left_out
            .sort_by(|one, other| one.path.cmp(&other.path));
        Ok(listing)
    }

    pub fn add(&mut self, path: PathBuf, metadata: &Metadata) -> Result<(), CantSave> {
        if metadata.is_dir() {
            self.folders.push(path);
            return Ok(());
        }
        if !metadata.is_file() && !metadata.is_symlink() {
            return Ok(());
        }
        let bytes = metadata.len();
        if often_holds_secrets(&path) {
            return self.leave_out(path, WhyLeftOut::OftenHoldsSecrets);
        }
        if bytes > self.limits.bytes_of_a_file {
            return self.leave_out(path, WhyLeftOut::TooLarge { bytes });
        }
        if metadata.is_file() && is_closed_to_tako(&self.folder.join(&path)) {
            return self.leave_out(path, WhyLeftOut::CantRead);
        }
        self.bytes += bytes;
        self.copied.push(path);
        self.check_limits()
    }

    fn add_unread(&mut self, error: &ignore::Error) -> Result<(), CantSave> {
        let is_gone = error
            .io_error()
            .is_some_and(|error| error.kind() == io::ErrorKind::NotFound);
        if is_gone {
            return Ok(());
        }
        match path_of(error) {
            Some(path) => self.leave_out(self.within(path), WhyLeftOut::CantRead),
            None => Err(CantSave::from(io::Error::other(error.to_string()))),
        }
    }

    fn leave_out(&mut self, path: PathBuf, why: WhyLeftOut) -> Result<(), CantSave> {
        self.left_out.push(LeftOut { path, why });
        self.check_limits()
    }

    fn check_time(&self) -> Result<(), CantSave> {
        let deadline = self.limits.deadline;
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(CantSave::from(io::Error::from(io::ErrorKind::TimedOut)));
        }
        Ok(())
    }

    fn check_limits(&self) -> Result<(), CantSave> {
        let files = self.copied.len() + self.left_out.len();
        if files > self.limits.files || self.bytes > self.limits.bytes {
            return Err(CantSave::HoldsTooMuch);
        }
        Ok(())
    }

    fn within(&self, path: &Path) -> PathBuf {
        within(self.folder, path).to_path_buf()
    }
}

fn within<'a>(folder: &Path, path: &'a Path) -> &'a Path {
    path.strip_prefix(folder).unwrap_or(path)
}

pub fn is_repo_of_its_own(entry: &DirEntry) -> bool {
    entry.depth() > 0
        && is_folder(entry)
        && !is_gits_own(entry)
        && fs::symlink_metadata(entry.path().join(GIT_FOLDER)).is_ok()
}

pub fn is_never_copied(entry: &DirEntry) -> bool {
    let name = entry.file_name();
    let is_a_known_one = if is_folder(entry) {
        is_never_looked_in(name)
    } else {
        name == NEVER_COPIED_FILE || is_gits_own(entry)
    };
    entry.depth() > 0 && is_a_known_one
}

pub fn is_never_looked_in(folder: &OsStr) -> bool {
    NEVER_COPIED_FOLDERS.iter().any(|known| folder == *known)
        || folder.eq_ignore_ascii_case(GIT_FOLDER)
}

fn is_folder(entry: &DirEntry) -> bool {
    entry.file_type().is_some_and(|kind| kind.is_dir())
}

fn is_gits_own(entry: &DirEntry) -> bool {
    entry.file_name().eq_ignore_ascii_case(GIT_FOLDER)
}

pub fn often_holds_secrets(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return false;
    };
    let name = name.to_string_lossy().to_lowercase();
    SECRET_NAMES.contains(&name.as_str())
        || SECRET_STARTS.iter().any(|start| name.starts_with(start))
        || SECRET_ENDS.iter().any(|end| name.ends_with(end))
}

pub fn is_closed_to_tako(path: &Path) -> bool {
    File::open(path).is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied)
}

pub fn path_of(error: &ignore::Error) -> Option<&Path> {
    match error {
        ignore::Error::WithPath { path, .. } => Some(path),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            path_of(err)
        }
        _ => None,
    }
}
