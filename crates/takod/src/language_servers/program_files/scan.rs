use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use tako_protocol::language_server::{OffReason, RepoProgram};
use tako_protocol::repo_or_folder::RepoOrFolder;

use super::cargo_config::CargoConfig;
use super::folders::{FoldersToCheck, names_a_program_file};
use super::named::{self, Named, Unreadable};
use super::paths::{real_path, real_place, without_dots};
use super::repo_code::is_repo_code;
use super::{CARGO_FOLDER, Kind, PROGRAM_FILES, files_read_from_above};
use crate::language_servers::choices::NeedsRepoCode;
use crate::trust::digest::{self, Hashes, bytes_hash};

const MOST_BYTES: u64 = 64 * 1024;
const MOST_FILES: usize = 200;
const MOST_REPO_PROGRAMS: usize = 20;
const MOST_JSON_BYTES: usize = 3 * 1024 * 1024;
const JSON_BYTES_PER_BYTE: usize = 6;
const JSON_BYTES_PER_LINE: usize = 40;

const NOT_A_FILE: &str = "This isn't a regular file.";
const TOO_BIG: &str = "This file is over 64 KiB.";
const NOT_TEXT: &str = "This file isn't UTF-8 text.";
const NOT_A_CARGO_CONFIG: &str = "tako can't read this file as a Cargo config.";
const NOT_JSON: &str = "tako can't read this file as JSON.";
const NOT_TOML: &str = "tako can't read this file as TOML.";
const BROKEN_LINK: &str = "This link points to a file that isn't there.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(String),
    Problem(Problem),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    Outside,
    TooMany,
    InTheFile(String),
}

impl Problem {
    pub fn text(&self, own: RepoOrFolder) -> String {
        let own = own.word();
        match self {
            Problem::Outside => format!("This file is outside the {own}."),
            Problem::TooMany => {
                format!("The {own} has too many program files, or they hold too much text.")
            }
            Problem::InTheFile(text) => text.clone(),
        }
    }

    fn hash(&self) -> String {
        let the_same_everywhere = self.text(RepoOrFolder::Repo);
        bytes_hash(format!("problem: {the_same_everywhere}").as_bytes())
    }
}

impl From<&str> for Problem {
    fn from(text: &str) -> Problem {
        Problem::InTheFile(text.to_string())
    }
}

impl Content {
    fn problem(problem: impl Into<Problem>) -> Content {
        Content::Problem(problem.into())
    }

    pub fn hash(&self) -> String {
        match self {
            Content::Text(text) => bytes_hash(text.as_bytes()),
            Content::Problem(problem) => problem.hash(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub(super) root: PathBuf,
    root_is_your_home: bool,
    looks_only_at_some_folders: bool,
    pub files: BTreeMap<String, Content>,
    named: BTreeMap<String, BTreeSet<Named>>,
    watched: BTreeSet<PathBuf>,
}

impl Found {
    pub fn digest(&self) -> String {
        let hashes: Hashes = self
            .files
            .iter()
            .map(|(path, content)| (path.clone(), content.hash()))
            .collect();
        digest::digest(&hashes)
    }

    pub fn needs_repo_code(&self, repo_folders: &[PathBuf]) -> Option<NeedsRepoCode> {
        self.files.keys().find_map(|file| {
            let has_repo_programs = !self.repo_programs(file, repo_folders).is_empty();
            let reason = OffReason::without_repo_code(Path::new(file), has_repo_programs)?;
            Some(NeedsRepoCode {
                reason,
                file: file.clone(),
            })
        })
    }

    pub fn repo_programs(&self, file: &str, repo_folders: &[PathBuf]) -> Vec<RepoProgram> {
        let Some(named) = self.named.get(file) else {
            return Vec::new();
        };
        let real_folders: Vec<PathBuf> = repo_folders
            .iter()
            .chain((!self.root_is_your_home).then_some(&self.root))
            .map(|folder| real_path(folder))
            .collect();
        named
            .iter()
            .filter(|named| is_repo_code(named, &real_folders))
            .take(MOST_REPO_PROGRAMS)
            .map(|named| self.shown_program(named))
            .collect()
    }

    fn shown_program(&self, named: &Named) -> RepoProgram {
        match named {
            Named::Program(path) | Named::MaybeProgram(path) => RepoProgram {
                name: self.shown_path(path),
                is_known: true,
            },
            Named::Unclear(value) => RepoProgram {
                name: value.clone(),
                is_known: false,
            },
        }
    }

    fn shown_path(&self, path: &Path) -> String {
        let plain = without_dots(path);
        plain
            .strip_prefix(&self.root)
            .unwrap_or(&plain)
            .to_string_lossy()
            .into_owned()
    }

    pub fn reads(&self, file: &Path) -> bool {
        self.watched.contains(file)
    }

    pub fn is_touched_by(&self, path: &Path) -> bool {
        let inside = path.strip_prefix(&self.root).unwrap_or(path);
        names_a_program_file(inside)
            || self.watched.iter().any(|watched| watched.starts_with(path))
            || path.is_symlink()
            || (!self.looks_only_at_some_folders
                && path.is_dir()
                && FoldersToCheck::under(path).next().is_some())
    }
}

pub fn scan(repo: &Path, folder: &Path, above_the_repo: &[PathBuf]) -> io::Result<Found> {
    let root = fs::canonicalize(repo)?;
    let folder = fs::canonicalize(folder)?;
    let mut scanner = Scanner::of(Found {
        root: root.clone(),
        ..Found::default()
    });
    for above in above_the_repo {
        scanner.check_folder_above_the_repo(above);
    }
    for above in folders_above(&root, &folder) {
        scanner.check_folder(above);
    }
    for folder in FoldersToCheck::under(&folder) {
        scanner.check_folder(&folder);
    }
    Ok(scanner.found)
}

pub fn scan_only(root: &Path, folders: &[PathBuf], root_is_your_home: bool) -> io::Result<Found> {
    let mut scanner = Scanner::of(Found {
        root: fs::canonicalize(root)?,
        root_is_your_home,
        looks_only_at_some_folders: true,
        ..Found::default()
    });
    for folder in folders {
        scanner.check_folder(folder);
    }
    Ok(scanner.found)
}

pub fn folders_above<'a>(repo: &Path, folder: &'a Path) -> impl Iterator<Item = &'a Path> {
    folder
        .ancestors()
        .skip(1)
        .take_while(move |above| above.starts_with(repo))
}

struct Scanner {
    found: Found,
    above_the_repo: BTreeSet<PathBuf>,
    includes_read: BTreeSet<(PathBuf, PathBuf)>,
    json_bytes: usize,
}

enum Located {
    Inside(PathBuf),
    Missing(PathBuf),
    Problem(Problem),
}

impl Scanner {
    fn of(found: Found) -> Scanner {
        Scanner {
            found,
            above_the_repo: BTreeSet::new(),
            includes_read: BTreeSet::new(),
            json_bytes: 0,
        }
    }

    fn check_folder_above_the_repo(&mut self, folder: &Path) {
        self.above_the_repo.extend(files_read_from_above(folder));
        self.check_files_in(folder, Kind::is_read_from_above);
    }

    fn check_folder(&mut self, folder: &Path) {
        if !self.is_walked_elsewhere(folder) {
            self.check_files_in(folder, |_| true);
        }
    }

    fn check_files_in(&mut self, folder: &Path, counts: impl Fn(Kind) -> bool) {
        let has_linked_cargo_folder = folder.join(CARGO_FOLDER).is_symlink();
        for (name, kind) in PROGRAM_FILES.into_iter().filter(|(_, kind)| counts(*kind)) {
            let path = folder.join(name);
            let may_appear = kind == Kind::CargoConfig && has_linked_cargo_folder;
            if path.is_symlink() || path.exists() || may_appear {
                let shown = self.found.shown_path(&path);
                self.check_file(&path, shown, kind);
            }
        }
    }

    fn is_walked_elsewhere(&self, folder: &Path) -> bool {
        folder.is_symlink()
            && fs::canonicalize(folder).is_ok_and(|real| {
                real.strip_prefix(&self.found.root)
                    .is_ok_and(|inside| !inside.components().any(is_git))
            })
    }

    fn check_file(&mut self, path: &Path, shown: String, kind: Kind) {
        if path.is_dir() {
            return;
        }
        self.found.watched.insert(without_dots(path));
        let content = match self.locate(path) {
            Located::Inside(real) => {
                self.found.watched.insert(real.clone());
                read(&real)
            }
            Located::Missing(real) => {
                self.found.watched.insert(real);
                return;
            }
            Located::Problem(problem) => Content::problem(problem),
        };
        let content = self.within_the_limits(&shown, content);
        let (content, includes) = match content {
            Content::Text(text) => match self.read_config(path, &shown, kind, &text) {
                Ok(includes) => (Content::Text(text), includes),
                Err(Unreadable) => (Content::problem(cant_read(kind)), Vec::new()),
            },
            problem => (problem, Vec::new()),
        };
        self.keep(shown, content);
        self.check_includes(path, includes);
    }

    fn read_config(
        &mut self,
        path: &Path,
        shown: &str,
        kind: Kind,
        text: &str,
    ) -> Result<Vec<PathBuf>, Unreadable> {
        let path = without_dots(path);
        let folder = path.parent().unwrap_or(&path);
        let (named, includes) = match kind {
            Kind::CargoConfig => {
                let config = CargoConfig::of(text)?;
                let base = folder.parent().unwrap_or(folder);
                (config.named(base), config.includes()?)
            }
            Kind::Toolchain => (named::toolchain::read(text)?, Vec::new()),
            Kind::RustProject => (named::project::read(text, folder)?, Vec::new()),
            Kind::RustAnalyzer => (Vec::new(), Vec::new()),
        };
        self.keep_named(shown, named);
        Ok(includes)
    }

    fn keep_named(&mut self, shown: &str, named: Vec<Named>) {
        let may_become_programs = named.iter().filter_map(|named| match named {
            Named::MaybeProgram(path) => Some(without_dots(path)),
            _ => None,
        });
        self.found.watched.extend(may_become_programs);
        let known = self.found.named.entry(shown.to_string()).or_default();
        known.extend(named);
    }

    fn keep(&mut self, shown: String, content: Content) {
        let files = &mut self.found.files;
        let is_known_problem = matches!(files.get(&shown), Some(Content::Problem(_)));
        let has_room = files.len() <= MOST_FILES || files.contains_key(&shown);
        if has_room && !is_known_problem {
            files.insert(shown, content);
        }
    }

    fn check_includes(&mut self, config: &Path, includes: Vec<PathBuf>) {
        let Some(folder) = config.parent() else {
            return;
        };
        let place = (real_path(config), real_path(folder));
        if includes.is_empty() || !self.includes_read.insert(place) {
            return;
        }
        for include in includes {
            let path = without_dots(&folder.join(include));
            let shown = self.found.shown_path(&real_path(&path));
            self.check_file(&path, shown, Kind::CargoConfig);
        }
    }

    fn locate(&self, path: &Path) -> Located {
        match real_place(path) {
            None => Located::Problem(BROKEN_LINK.into()),
            Some(real) if !self.may_show(path, &real) => Located::Problem(Problem::Outside),
            Some(real) if real.exists() => Located::Inside(real),
            Some(real) => Located::Missing(real),
        }
    }

    fn may_show(&self, path: &Path, real: &Path) -> bool {
        real.starts_with(&self.found.root) || self.above_the_repo.contains(path)
    }

    fn within_the_limits(&mut self, shown: &str, content: Content) -> Content {
        let is_new = !self.found.files.contains_key(shown);
        if let Content::Text(text) = &content
            && is_new
        {
            self.json_bytes +=
                text.len() * JSON_BYTES_PER_BYTE + text.lines().count() * JSON_BYTES_PER_LINE;
        }
        let is_too_much = self.json_bytes > MOST_JSON_BYTES || self.found.files.len() >= MOST_FILES;
        if is_new && is_too_much {
            Content::problem(Problem::TooMany)
        } else {
            content
        }
    }
}

fn is_git(part: Component<'_>) -> bool {
    part.as_os_str() == ".git"
}

fn cant_read(kind: Kind) -> &'static str {
    match kind {
        Kind::CargoConfig => NOT_A_CARGO_CONFIG,
        Kind::RustProject => NOT_JSON,
        Kind::Toolchain | Kind::RustAnalyzer => NOT_TOML,
    }
}

fn read(path: &Path) -> Content {
    let is_a_file = fs::metadata(path).is_ok_and(|metadata| metadata.is_file());
    if !is_a_file {
        return Content::problem(NOT_A_FILE);
    }
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|file| file.take(MOST_BYTES + 1).read_to_end(&mut bytes));
    match read {
        Err(error) => {
            let why = format!("tako can't read this file: {error}.");
            Content::Problem(Problem::InTheFile(why))
        }
        Ok(length) if length as u64 > MOST_BYTES => Content::problem(TOO_BIG),
        Ok(_) => String::from_utf8(bytes)
            .map(Content::Text)
            .unwrap_or_else(|_| Content::problem(NOT_TEXT)),
    }
}

#[cfg(test)]
mod tests;
