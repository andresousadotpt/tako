use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc;

use ignore::WalkBuilder;
use tako_protocol::first_commit::{FirstCommit, FirstCommitRow, WhyNotCommitted};

use super::CantMake;
use super::repo_now::RepoNow;
use crate::copies::listing::{self, Limits, NEVER_COPIED_FILE, NEVER_COPIED_FOLDERS};
use crate::git::Git;
use crate::git::first_commit::{self, EmptyRepo};

const REVISION_CONTEXT: &str = "tako first commit: the files of a folder and its git state";
const MOST_ROWS: usize = 2_000;
const GIT_FOLDER: &str = ".git";
const HEAD: &str = "HEAD";
pub const GITIGNORE: &str = ".gitignore";

#[derive(Debug)]
pub struct FolderFiles {
    pub repo: RepoNow,
    pub files: Vec<FolderFile>,
    pub kept_out: Vec<KeptOut>,
    pub revision: String,
}

#[derive(Debug)]
pub struct FolderFile {
    pub path: PathBuf,
    pub why_not: Option<WhyNotCommitted>,
    metadata: Metadata,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeptOut {
    pub path: PathBuf,
    pub is_folder: bool,
    pub why: KeptOutBecause,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum KeptOutBecause {
    RepoOfItsOwn,
    CantRead,
    MadeByTools,
}

pub fn look(git: &Git, folder: &Path, own: Option<&OsStr>) -> Result<FolderFiles, CantMake> {
    let repo = RepoNow::of(git, folder)?;
    let listed = list(git, folder, repo.git_folder()?)?;
    let mut found = Sorted::by_a_walk(folder, own)?;
    for path in listed {
        if own.is_none_or(|own| !path.starts_with(own)) {
            found.add(path.components().collect())?;
        }
    }
    let files = FolderFiles {
        revision: String::new(),
        files: found.files.into_values().collect(),
        kept_out: found.kept_out.into_iter().collect(),
        repo,
    };
    files.check_limits()?;
    let revision = files.revision(folder)?;
    Ok(FolderFiles { revision, ..files })
}

fn list(git: &Git, folder: &Path, git_folder: Option<&Path>) -> Result<Vec<PathBuf>, CantMake> {
    let folders = NEVER_COPIED_FOLDERS.map(|name| format!("{name}/"));
    let mut never: Vec<&str> = folders.iter().map(String::as_str).collect();
    never.push(NEVER_COPIED_FILE);
    let files = match git_folder {
        Some(git_folder) => first_commit::files(git, git_folder, folder, &never)?,
        None => {
            let empty = EmptyRepo::make(git)?;
            first_commit::files(git, &empty.git_folder(), folder, &never)?
        }
    };
    Ok(files)
}

struct Sorted<'a> {
    folder: &'a Path,
    files: BTreeMap<PathBuf, FolderFile>,
    kept_out: BTreeSet<KeptOut>,
    looked_at: HashMap<PathBuf, Kind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Folder,
    Repo,
    NoFolder,
}

impl<'a> Sorted<'a> {
    fn by_a_walk(folder: &'a Path, own: Option<&OsStr>) -> io::Result<Sorted<'a>> {
        fs::read_dir(folder)?;
        let mut sorted = Sorted {
            folder,
            files: BTreeMap::new(),
            kept_out: BTreeSet::new(),
            looked_at: HashMap::new(),
        };
        let (found, kept_out) = mpsc::channel();
        let (root, own) = (folder.to_path_buf(), own.map(OsStr::to_os_string));
        let entries = WalkBuilder::new(folder)
            .standard_filters(false)
            .git_ignore(true)
            .git_exclude(true)
            .git_global(true)
            .require_git(false)
            .follow_links(false)
            .filter_entry(move |entry| {
                let is_own = entry.depth() == 1 && own.as_deref() == Some(entry.file_name());
                if is_own || entry.file_name().eq_ignore_ascii_case(GIT_FOLDER) {
                    return false;
                }
                let why = if listing::is_repo_of_its_own(entry) {
                    KeptOutBecause::RepoOfItsOwn
                } else if listing::is_never_copied(entry) {
                    KeptOutBecause::MadeByTools
                } else {
                    return true;
                };
                let _ = found.send(KeptOut {
                    path: within(&root, entry.path()),
                    is_folder: entry.file_type().is_some_and(|kind| kind.is_dir()),
                    why,
                });
                false
            })
            .build();
        for error in entries.filter_map(Result::err) {
            let is_gone = error.io_error().is_some_and(is_not_found);
            if let Some(path) = listing::path_of(&error).filter(|_| !is_gone) {
                sorted.cant_read(&within(folder, path));
            }
        }
        sorted.kept_out.extend(kept_out);
        Ok(sorted)
    }

    fn add(&mut self, path: PathBuf) -> io::Result<()> {
        if let Some(made) = made_by_tools(&path) {
            self.keep_out(made, KeptOutBecause::MadeByTools);
            return Ok(());
        }
        let above: Vec<PathBuf> = path.ancestors().skip(1).map(Path::to_path_buf).collect();
        for folder in above.into_iter().rev().filter(|one| one != Path::new("")) {
            match self.kind_of(&folder) {
                Kind::Folder => {}
                Kind::Repo => {
                    self.keep_out(folder, KeptOutBecause::RepoOfItsOwn);
                    return Ok(());
                }
                Kind::NoFolder => return Ok(()),
            }
        }
        let metadata = match fs::symlink_metadata(self.folder.join(&path)) {
            Ok(metadata) => metadata,
            Err(error) if is_not_found(&error) => return Ok(()),
            Err(error) => return Err(error),
        };
        if metadata.is_dir() && self.kind_of(&path) == Kind::Repo {
            self.keep_out(path, KeptOutBecause::RepoOfItsOwn);
        } else if metadata.is_file() && listing::is_closed_to_tako(&self.folder.join(&path)) {
            self.cant_read(&path);
        } else if metadata.is_file() || metadata.is_symlink() {
            let why_not = why_not(&path, &metadata);
            let file = FolderFile {
                path: path.clone(),
                why_not,
                metadata,
            };
            self.files.insert(path, file);
        }
        Ok(())
    }

    fn kind_of(&mut self, path: &Path) -> Kind {
        if let Some(kind) = self.looked_at.get(path) {
            return *kind;
        }
        let here = self.folder.join(path);
        let is_folder = fs::symlink_metadata(&here).is_ok_and(|found| found.is_dir());
        let kind = if !is_folder {
            Kind::NoFolder
        } else if fs::symlink_metadata(here.join(GIT_FOLDER)).is_ok() {
            Kind::Repo
        } else {
            Kind::Folder
        };
        self.looked_at.insert(path.to_path_buf(), kind);
        kind
    }

    fn cant_read(&mut self, path: &Path) {
        self.keep_out(path.to_path_buf(), KeptOutBecause::CantRead);
    }

    fn keep_out(&mut self, path: PathBuf, why: KeptOutBecause) {
        let found = fs::symlink_metadata(self.folder.join(&path));
        self.kept_out.insert(KeptOut {
            is_folder: found.is_ok_and(|found| found.is_dir()),
            path,
            why,
        });
    }
}

fn is_not_found(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
}

fn within(folder: &Path, path: &Path) -> PathBuf {
    path.strip_prefix(folder).unwrap_or(path).to_path_buf()
}

fn made_by_tools(path: &Path) -> Option<PathBuf> {
    if path.file_name() == Some(OsStr::new(NEVER_COPIED_FILE)) {
        return Some(path.to_path_buf());
    }
    let is_a_tools = |folder: &&Path| {
        let name = folder.file_name();
        name.is_some_and(|name| NEVER_COPIED_FOLDERS.iter().any(|known| name == *known))
    };
    path.ancestors()
        .skip(1)
        .filter(is_a_tools)
        .last()
        .map(Path::to_path_buf)
}

fn why_not(path: &Path, metadata: &Metadata) -> Option<WhyNotCommitted> {
    if listing::often_holds_secrets(path) {
        Some(WhyNotCommitted::OftenHoldsSecrets)
    } else if metadata.is_file() && metadata.len() > Limits::default().bytes_of_a_file {
        Some(WhyNotCommitted::TooLarge)
    } else {
        None
    }
}

impl From<KeptOutBecause> for WhyNotCommitted {
    fn from(why: KeptOutBecause) -> WhyNotCommitted {
        match why {
            KeptOutBecause::RepoOfItsOwn => WhyNotCommitted::RepoOfItsOwn,
            KeptOutBecause::CantRead => WhyNotCommitted::CantRead,
            KeptOutBecause::MadeByTools => WhyNotCommitted::MadeByTools,
        }
    }
}

impl KeptOut {
    fn row(&self) -> FirstCommitRow {
        let slash = if self.is_folder { "/" } else { "" };
        FirstCommitRow {
            path: format!("{}{slash}", self.path.to_string_lossy()),
            files: 0,
            bytes: 0,
            why_not: Some(self.why.into()),
        }
    }
}

impl FolderFile {
    pub fn top_folder(&self) -> Option<&Path> {
        let mut parts = self.path.components();
        match (parts.next(), parts.next()) {
            (Some(Component::Normal(top)), Some(_)) => Some(Path::new(top)),
            _ => None,
        }
    }

    pub fn row_path(&self) -> String {
        match self.top_folder().filter(|_| self.why_not.is_none()) {
            Some(top) => format!("{}/", top.to_string_lossy()),
            None => self.path.to_string_lossy().into_owned(),
        }
    }

    fn is_hashed_by_its_text(&self) -> bool {
        self.metadata.is_file() && self.path == Path::new(GITIGNORE)
    }

    fn add_to(&self, revision: &mut blake3::Hasher) {
        add(revision, self.path.as_os_str().as_bytes());
        revision.update(&[u8::from(self.why_not.is_some())]);
        let found = &self.metadata;
        for number in [found.size(), u64::from(found.mode())] {
            revision.update(&number.to_le_bytes());
        }
        if self.is_hashed_by_its_text() {
            return;
        }
        for number in [found.dev(), found.ino()] {
            revision.update(&number.to_le_bytes());
        }
        let times = [
            found.mtime(),
            found.mtime_nsec(),
            found.ctime(),
            found.ctime_nsec(),
        ];
        for number in times {
            revision.update(&number.to_le_bytes());
        }
    }
}

impl FolderFiles {
    pub fn first_commit(&self) -> FirstCommit {
        FirstCommit {
            has_git: self.repo != RepoNow::NoRepo,
            rows: self.rows(),
            revision: self.revision.clone(),
        }
    }

    pub fn rows(&self) -> Vec<FirstCommitRow> {
        let mut grouped: BTreeMap<(bool, bool, String), FirstCommitRow> = BTreeMap::new();
        for file in &self.files {
            let path = file.row_path();
            let is_unchecked = file.why_not.is_some();
            let row = grouped
                .entry((is_unchecked, !path.ends_with('/'), path.clone()))
                .or_insert(FirstCommitRow {
                    path,
                    files: 0,
                    bytes: 0,
                    why_not: file.why_not,
                });
            row.files += 1;
            row.bytes += file.metadata.len();
        }
        let kept_out = self.kept_out.iter().map(KeptOut::row);
        grouped.into_values().chain(kept_out).collect()
    }

    fn check_limits(&self) -> Result<(), CantMake> {
        let limits = Limits::default();
        let checked = self.files.iter().filter(|file| file.why_not.is_none());
        let bytes: u64 = checked.map(|file| file.metadata.len()).sum();
        let holds_too_much = self.files.len() > limits.files
            || bytes > limits.bytes
            || self.rows().len() > MOST_ROWS;
        if holds_too_much {
            return Err(CantMake::HoldsTooMuch);
        }
        Ok(())
    }

    fn revision(&self, folder: &Path) -> io::Result<String> {
        let mut revision = blake3::Hasher::new_derive_key(REVISION_CONTEXT);
        for file in &self.files {
            file.add_to(&mut revision);
        }
        for kept_out in &self.kept_out {
            add(&mut revision, kept_out.row().path.as_bytes());
        }
        add(&mut revision, &bytes_of(&folder.join(GITIGNORE))?);
        if let RepoNow::NoCommit { git_folder } = &self.repo {
            add(&mut revision, &bytes_of(&git_folder.join(HEAD))?);
        }
        Ok(revision.finalize().to_hex().to_string())
    }
}

fn add(revision: &mut blake3::Hasher, bytes: &[u8]) {
    revision.update(&(bytes.len() as u64).to_le_bytes());
    revision.update(bytes);
}

fn bytes_of(path: &Path) -> io::Result<Vec<u8>> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.is_file() => fs::read(path),
        Ok(_) => Ok(Vec::new()),
        Err(error) if is_not_found(&error) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}
