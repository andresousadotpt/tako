use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use super::folders::{FoldersToCheck, names_a_program_file};
use super::{CARGO_CONFIGS, CARGO_FOLDER, PROGRAM_FILES, RUST_ANALYZER_TOML, cargo_config};
use crate::trust::digest::{self, Hashes, bytes_hash};

const MOST_BYTES: u64 = 64 * 1024;
const MOST_FILES: usize = 200;
const MOST_JSON_BYTES: usize = 3 * 1024 * 1024;
const JSON_BYTES_PER_BYTE: usize = 6;
const JSON_BYTES_PER_LINE: usize = 40;

const OUTSIDE: &str = "This file is outside the repo.";
const NOT_A_FILE: &str = "This isn't a regular file.";
const TOO_BIG: &str = "This file is over 64 KiB.";
const NOT_TEXT: &str = "This file isn't UTF-8 text.";
const NOT_TOML: &str = "tako can't read this file as a Cargo config.";
const BROKEN_LINK: &str = "This link points to a file that isn't there.";
const TOO_MANY: &str = "The repo has too many program files, or they hold too much text.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(String),
    Problem(String),
}

impl Content {
    fn problem(text: &str) -> Content {
        Content::Problem(text.to_string())
    }

    pub fn hash(&self) -> String {
        match self {
            Content::Text(text) => bytes_hash(text.as_bytes()),
            Content::Problem(problem) => bytes_hash(format!("problem: {problem}").as_bytes()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    root: PathBuf,
    pub files: BTreeMap<String, Content>,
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

    pub fn has_rust_analyzer_toml(&self) -> bool {
        self.files
            .keys()
            .any(|path| Path::new(path).ends_with(RUST_ANALYZER_TOML))
    }

    pub fn is_touched_by(&self, path: &Path) -> bool {
        let inside = path.strip_prefix(&self.root).unwrap_or(path);
        names_a_program_file(inside)
            || self.watched.iter().any(|watched| watched.starts_with(path))
            || path.is_symlink()
            || (path.is_dir() && FoldersToCheck::under(path).next().is_some())
    }
}

pub fn scan(repo: &Path, folder: &Path) -> io::Result<Found> {
    let root = fs::canonicalize(repo)?;
    let folder = fs::canonicalize(folder)?;
    let mut scanner = Scanner {
        found: Found {
            root: root.clone(),
            ..Found::default()
        },
        includes_read: BTreeSet::new(),
        json_bytes: 0,
    };
    for above in folders_above(&root, &folder) {
        scanner.check_folder(above);
    }
    for folder in FoldersToCheck::under(&folder) {
        scanner.check_folder(&folder);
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
    includes_read: BTreeSet<(PathBuf, PathBuf)>,
    json_bytes: usize,
}

enum Located {
    Inside(PathBuf),
    Missing(PathBuf),
    Problem(&'static str),
}

impl Scanner {
    fn check_folder(&mut self, folder: &Path) {
        if self.is_walked_elsewhere(folder) {
            return;
        }
        let has_linked_cargo_folder = folder.join(CARGO_FOLDER).is_symlink();
        for name in PROGRAM_FILES {
            let path = folder.join(name);
            let is_cargo_config = CARGO_CONFIGS.contains(&name);
            let may_appear = is_cargo_config && has_linked_cargo_folder;
            if path.is_symlink() || path.exists() || may_appear {
                let shown = self.shown_path(&path);
                self.check_file(&path, shown, is_cargo_config);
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

    fn check_file(&mut self, path: &Path, shown: String, is_cargo_config: bool) {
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
            Content::Text(text) if is_cargo_config => match cargo_config::includes(&text) {
                Ok(includes) => (Content::Text(text), includes),
                Err(cargo_config::Unreadable) => (Content::problem(NOT_TOML), Vec::new()),
            },
            content => (content, Vec::new()),
        };
        self.keep(shown, content);
        self.check_includes(path, includes);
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
            let path = folder.join(include);
            let shown = self.shown_path(&real_path(&path));
            self.check_file(&path, shown, true);
        }
    }

    fn locate(&self, path: &Path) -> Located {
        match fs::canonicalize(path) {
            Ok(real) if real.starts_with(&self.found.root) => Located::Inside(real),
            Ok(_) => Located::Problem(OUTSIDE),
            Err(_) => self.locate_missing(path),
        }
    }

    fn locate_missing(&self, path: &Path) -> Located {
        let mut missing = path;
        while let Some(parent) = missing.parent() {
            if missing.exists() {
                break;
            }
            if missing.is_symlink() {
                return Located::Problem(BROKEN_LINK);
            }
            missing = parent;
        }
        let rest = path.strip_prefix(missing).unwrap_or(Path::new(""));
        let real = without_dots(&real_path(missing).join(rest));
        if real.starts_with(&self.found.root) {
            Located::Missing(real)
        } else {
            Located::Problem(OUTSIDE)
        }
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
            Content::problem(TOO_MANY)
        } else {
            content
        }
    }

    fn shown_path(&self, path: &Path) -> String {
        let plain = without_dots(path);
        plain
            .strip_prefix(&self.found.root)
            .unwrap_or(&plain)
            .to_string_lossy()
            .into_owned()
    }
}

fn is_git(part: Component<'_>) -> bool {
    part.as_os_str() == ".git"
}

fn real_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn without_dots(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                plain.pop();
            }
            Component::CurDir => {}
            part => plain.push(part),
        }
    }
    plain
}

fn read(path: &Path) -> Content {
    let is_a_file = fs::metadata(path).is_ok_and(|metadata| metadata.is_file());
    if !is_a_file {
        return Content::problem(NOT_A_FILE);
    }
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|file| file.take(MOST_BYTES + 1).read_to_end(&mut bytes));
    match read {
        Err(error) => Content::Problem(format!("tako can't read this file: {error}.")),
        Ok(length) if length as u64 > MOST_BYTES => Content::problem(TOO_BIG),
        Ok(_) => String::from_utf8(bytes)
            .map(Content::Text)
            .unwrap_or_else(|_| Content::problem(NOT_TEXT)),
    }
}

#[cfg(test)]
mod tests;
