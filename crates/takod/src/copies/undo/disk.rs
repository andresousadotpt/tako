use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::{File, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use tako_platform::files::{Folder, Found, Mode, copy_permissions};
use tako_protocol::folder::WhyNotPutBack;

use crate::copies::at_save::FolderAtSave;
use crate::copies::tree::{Entry, Kind};
use crate::error::without_code;

const GIT_FOLDER: &str = ".git";
const RUNS_FOR_YOU: u32 = 0o100;
const RUNS: u32 = 0o111;
const CAN_READ: u32 = 0o444;
const ONLY_YOU: Mode = 0o600;
const ONLY_YOU_IN_A_FOLDER: Mode = 0o700;
const NEW_FOLDER: Mode = 0o777;
const NEW_FILE: Mode = 0o666;
const NEW_PROGRAM: Mode = 0o777;

static LAST_NAME: AtomicU64 = AtomicU64::new(0);

pub type Blobs = BTreeMap<String, Vec<u8>>;

pub struct Problem(pub WhyNotPutBack);

pub struct Copied<'a> {
    pub entry: &'a Entry,
    pub bytes: &'a [u8],
}

pub struct Make<'a> {
    pub private: &'a dyn Fn(&Path) -> Option<Mode>,
    pub made: &'a mut Vec<PathBuf>,
}

pub struct Place<'a> {
    pub folder: Folder,
    pub path: &'a Path,
    pub name: &'a OsStr,
}

pub struct SetAside {
    name: OsString,
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Problem {
        Problem::failed(without_code(&error))
    }
}

impl Problem {
    pub fn failed(message: impl Into<String>) -> Problem {
        Problem(WhyNotPutBack::Failed {
            message: message.into(),
        })
    }

    pub fn in_the_way(path: &Path) -> Problem {
        Problem(WhyNotPutBack::InTheWay {
            what: super::shown(path),
        })
    }

    fn changed_again() -> Problem {
        Problem(WhyNotPutBack::ChangedAgain)
    }

    fn kept_as(path: &Path, name: &OsStr) -> Problem {
        let kept = path.with_file_name(name);
        Problem::failed(format!(
            "It changed while tako worked, so tako kept that file as {}",
            kept.display()
        ))
    }
}

pub fn open_folder_of<'a>(
    root: &Folder,
    path: &'a Path,
    mut make: Option<Make>,
) -> Result<Place<'a>, Problem> {
    let outside = || Problem::failed("The path isn't in the folder");
    let is_inside = path
        .components()
        .all(|part| matches!(part, Component::Normal(name) if !is_gits(name)));
    let (Some(name), Some(parent), true) = (path.file_name(), path.parent(), is_inside) else {
        return Err(outside());
    };
    let mut folder = root.open_folder(OsStr::new("."))?;
    let mut so_far = PathBuf::new();
    for part in parent {
        so_far.push(part);
        folder = match folder.open_folder(part) {
            Ok(inside) => inside,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let Some(make) = make.as_mut() else {
                    return Err(Problem::changed_again());
                };
                let mode = (make.private)(&so_far).unwrap_or(NEW_FOLDER);
                folder.create_folder_with(part, mode | ONLY_YOU_IN_A_FOLDER)?;
                make.made.push(so_far.clone());
                folder.open_folder(part)?
            }
            Err(error) => {
                return Err(match folder.find(part) {
                    Ok(Found::File(_) | Found::Link(_)) => Problem::in_the_way(&so_far),
                    _ => Problem::from(error),
                });
            }
        };
        if !matches!(folder.find(OsStr::new(GIT_FOLDER)), Ok(Found::Nothing)) {
            return Err(Problem::in_the_way(&so_far));
        }
    }
    Ok(Place { folder, path, name })
}

fn is_gits(name: &OsStr) -> bool {
    name.eq_ignore_ascii_case(GIT_FOLDER)
}

impl Place<'_> {
    pub fn check(
        &self,
        name: &OsStr,
        copied: &Copied,
        at_the_base: Option<&FolderAtSave>,
    ) -> Result<Option<File>, Problem> {
        match (self.folder.find(name)?, copied.entry.kind) {
            (Found::Link(target), Kind::Link) if target.as_os_str().as_bytes() == copied.bytes => {
                Ok(None)
            }
            (Found::File(mut file), Kind::File | Kind::Program) => {
                if !is_same(&mut file, copied)? {
                    return Err(Problem::changed_again());
                }
                let metadata = file.metadata()?;
                if at_the_base.is_some_and(|before| before.has_a_copy_of(&metadata)) {
                    Ok(Some(file))
                } else {
                    Err(Problem(WhyNotPutBack::NoCopy))
                }
            }
            _ => Err(Problem::changed_again()),
        }
    }

    pub fn write_aside(
        &self,
        new: &Copied,
        like: Option<&File>,
        private: Option<Mode>,
    ) -> Result<OsString, Problem> {
        let name = free_name();
        let written = self.write_to(&name, new, like, private);
        if written.is_err() {
            let _ = self.folder.remove(&name);
        }
        written.map(|()| name).map_err(Problem::from)
    }

    fn write_to(
        &self,
        name: &OsStr,
        new: &Copied,
        like: Option<&File>,
        private: Option<Mode>,
    ) -> io::Result<()> {
        if new.entry.kind == Kind::Link {
            let target = Path::new(OsStr::from_bytes(new.bytes));
            return self.folder.create_link(name, target);
        }
        let is_a_program = new.entry.kind == Kind::Program;
        let when_new = if is_a_program { NEW_PROGRAM } else { NEW_FILE };
        let mode = match like {
            Some(_) => ONLY_YOU,
            None => private.map_or(when_new, |mode| mode & when_new),
        };
        let mut file = self.folder.create_file_with(name, mode)?;
        file.write_all(new.bytes)?;
        if let Some(like) = like {
            copy_permissions(like, &file)?;
            let mode = file.metadata()?.permissions().mode();
            let mode = private.map_or(mode, |private| mode & u32::from(private));
            let mode = if is_a_program {
                mode | RUNS_FOR_YOU | ((mode & CAN_READ) >> 2)
            } else {
                mode & !RUNS
            };
            file.set_permissions(Permissions::from_mode(mode))?;
        }
        Ok(())
    }

    pub fn swap_with(
        &self,
        aside: &OsStr,
        now: &Copied,
        new: &Copied,
        at_the_base: Option<&FolderAtSave>,
    ) -> Result<(), Problem> {
        if let Err(error) = self.folder.swap(aside, self.name) {
            self.folder.remove(aside)?;
            return Err(Problem::from(error));
        }
        let Err(problem) = self.check(aside, now, at_the_base) else {
            self.folder.remove(aside)?;
            return Ok(());
        };
        self.folder
            .swap(aside, self.name)
            .map_err(|_| Problem::kept_as(self.path, aside))?;
        if self.is_what_tako_wrote(aside, new) {
            self.folder.remove(aside)?;
            Err(problem)
        } else {
            Err(Problem::kept_as(self.path, aside))
        }
    }

    fn is_what_tako_wrote(&self, name: &OsStr, new: &Copied) -> bool {
        match self.folder.find(name) {
            Ok(Found::File(mut file)) => is_same(&mut file, new).unwrap_or(false),
            Ok(Found::Link(target)) => {
                new.entry.kind == Kind::Link && target.as_os_str().as_bytes() == new.bytes
            }
            _ => false,
        }
    }

    pub fn set_aside(
        &self,
        now: &Copied,
        at_the_base: Option<&FolderAtSave>,
    ) -> Result<SetAside, Problem> {
        self.check(self.name, now, at_the_base)?;
        let aside = SetAside { name: free_name() };
        self.folder.rename_to_a_free_name(self.name, &aside.name)?;
        match self.check(&aside.name, now, at_the_base) {
            Ok(_) => Ok(aside),
            Err(problem) => {
                self.bring_back(&aside)?;
                Err(problem)
            }
        }
    }

    pub fn bring_back(&self, aside: &SetAside) -> Result<(), Problem> {
        self.folder
            .rename_to_a_free_name(&aside.name, self.name)
            .map_err(|_| Problem::kept_as(self.path, &aside.name))
    }

    pub fn drop_for_good(&self, aside: &SetAside) -> Result<(), Problem> {
        Ok(self.folder.remove(&aside.name)?)
    }

    pub fn put_in_place(&self, aside: &OsStr) -> Result<(), Problem> {
        let Err(error) = self.folder.rename_to_a_free_name(aside, self.name) else {
            return Ok(());
        };
        self.folder.remove(aside)?;
        Err(match error.kind() {
            io::ErrorKind::AlreadyExists => Problem::in_the_way(self.path),
            _ => Problem::from(error),
        })
    }
}

fn is_same(file: &mut File, copied: &Copied) -> io::Result<bool> {
    let metadata = file.metadata()?;
    let is_a_program = metadata.permissions().mode() & RUNS_FOR_YOU != 0;
    if is_a_program != (copied.entry.kind == Kind::Program) || metadata.len() != copied.entry.size {
        return Ok(false);
    }
    let mut bytes = Vec::with_capacity(copied.bytes.len());
    file.take(copied.entry.size.saturating_add(1))
        .read_to_end(&mut bytes)?;
    Ok(bytes == copied.bytes)
}

fn free_name() -> OsString {
    let number = LAST_NAME.fetch_add(1, Ordering::Relaxed);
    OsString::from(format!(".tako-undo-{}-{number}", std::process::id()))
}
