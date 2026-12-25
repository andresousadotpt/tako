use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use tako_platform::files::{Folder, Mode};
use tako_protocol::folder::WhyNotPutBack;

use super::disk::{Blobs, Copied, Make, Problem, open_folder_of};
use super::plan::Unit;
use crate::copies::at_save::FolderAtSave;
use crate::copies::tree::{Entry, Tree};
use crate::git::{Git, objects};

const BYTES_AT_ONCE: u64 = 64 * 1024 * 1024;

pub struct PutBack<'a> {
    pub git: &'a Git,
    pub root: &'a Path,
    pub now: &'a Tree,
    pub wanted: &'a Tree,
    pub at_the_base: Option<&'a FolderAtSave>,
    pub as_wanted: Option<&'a FolderAtSave>,
    pub is_new_folder: &'a dyn Fn(&Path) -> bool,
}

#[derive(Debug, Default)]
pub struct Folders {
    pub problems: Vec<Option<WhyNotPutBack>>,
    pub made: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Turn {
    OnlyGoesAway,
    GetsItsOldName,
    ComesBack,
}

impl PutBack<'_> {
    pub fn every(&self, units: &[Unit]) -> Folders {
        let mut folders = Folders {
            problems: vec![None; units.len()],
            made: Vec::new(),
        };
        let mut in_order: Vec<usize> = (0..units.len()).collect();
        in_order.sort_by_key(|index| self.turn_of(&units[*index]));
        for turn in in_order
            .chunk_by(|one, other| self.turn_of(&units[*one]) == self.turn_of(&units[*other]))
        {
            self.some(units, turn, &mut folders);
            self.remove_emptied(units);
        }
        let in_the_way: Vec<usize> = in_order
            .into_iter()
            .filter(|index| {
                matches!(
                    folders.problems[*index],
                    Some(WhyNotPutBack::InTheWay { .. })
                )
            })
            .collect();
        self.some(units, &in_the_way, &mut folders);
        self.remove_emptied(units);
        self.forget_unused(&mut folders.made);
        folders
    }

    fn turn_of(&self, unit: &Unit) -> Turn {
        let mut comes_back = unit
            .paths
            .iter()
            .filter(|path| self.wanted.get(path).is_some());
        match (comes_back.next(), unit.paths.len()) {
            (None, _) => Turn::OnlyGoesAway,
            (Some(_), 1) => Turn::ComesBack,
            (Some(_), _) => Turn::GetsItsOldName,
        }
    }

    fn some(&self, units: &[Unit], chosen: &[usize], folders: &mut Folders) {
        let mut rest = chosen;
        while !rest.is_empty() {
            let (now, later) = rest.split_at(self.how_many_fit(units, rest));
            let read = self.blobs(units, now);
            for index in now {
                let done = match &read {
                    Ok(blobs) => self.one(&units[*index], blobs, &mut folders.made),
                    Err(error) => Err(Problem::failed(error.to_string())),
                };
                folders.problems[*index] = done.err().map(|Problem(why)| why);
            }
            rest = later;
        }
    }

    fn how_many_fit(&self, units: &[Unit], chosen: &[usize]) -> usize {
        let mut bytes = 0;
        let fit = chosen.iter().take_while(|index| {
            let entries = self.entries(&units[**index]);
            bytes += entries.map(|entry| entry.size).sum::<u64>();
            bytes <= BYTES_AT_ONCE
        });
        fit.count().max(1)
    }

    fn entries(&self, unit: &Unit) -> impl Iterator<Item = &Entry> {
        let paths = unit.paths.iter();
        paths.flat_map(|path| {
            [self.now.get(path), self.wanted.get(path)]
                .into_iter()
                .flatten()
        })
    }

    fn blobs(&self, units: &[Unit], chosen: &[usize]) -> Result<Blobs, crate::git::GitError> {
        let entries = chosen.iter().flat_map(|index| self.entries(&units[*index]));
        let ids: BTreeSet<&str> = entries.map(|entry| entry.id.as_str()).collect();
        objects::blobs(self.git, self.root, &ids)
    }

    fn one(&self, unit: &Unit, blobs: &Blobs, made: &mut Vec<PathBuf>) -> Result<(), Problem> {
        let root = Folder::open(self.root)?;
        match unit.paths.as_slice() {
            [path] => match (
                copied(self.now, path, blobs)?,
                copied(self.wanted, path, blobs)?,
            ) {
                (Some(now), Some(wanted)) => self.replace(&root, path, &now, &wanted),
                (Some(now), None) => {
                    let place = open_folder_of(&root, path, None)?;
                    let aside = place.set_aside(&now, self.at_the_base)?;
                    place.drop_for_good(&aside)
                }
                (None, Some(wanted)) => self.create(&root, path, &wanted, made),
                (None, None) => Ok(()),
            },
            [new, old] => match (
                copied(self.now, new, blobs)?,
                copied(self.wanted, old, blobs)?,
            ) {
                (Some(now), Some(wanted)) => {
                    let place = open_folder_of(&root, new, None)?;
                    let aside = place.set_aside(&now, self.at_the_base)?;
                    match self.create(&root, old, &wanted, made) {
                        Ok(()) => place.drop_for_good(&aside),
                        Err(problem) => {
                            place.bring_back(&aside)?;
                            Err(problem)
                        }
                    }
                }
                _ => Err(Problem::failed("tako can't read its copy")),
            },
            _ => Ok(()),
        }
    }

    fn replace(
        &self,
        root: &Folder,
        path: &Path,
        now: &Copied,
        wanted: &Copied,
    ) -> Result<(), Problem> {
        let place = open_folder_of(root, path, None)?;
        let current = place.check(place.name, now, self.at_the_base)?;
        let aside = place.write_aside(wanted, current.as_ref(), self.private_mode_of(path))?;
        place.swap_with(&aside, now, wanted, self.at_the_base)
    }

    fn create(
        &self,
        root: &Folder,
        path: &Path,
        wanted: &Copied,
        made: &mut Vec<PathBuf>,
    ) -> Result<(), Problem> {
        let private = |folder: &Path| self.private_mode_of(folder);
        let make = Make {
            private: &private,
            made,
        };
        let place = open_folder_of(root, path, Some(make))?;
        let aside = place.write_aside(wanted, None, self.private_mode_of(path))?;
        place.put_in_place(&aside)
    }

    fn private_mode_of(&self, path: &Path) -> Option<Mode> {
        self.as_wanted
            .and_then(|as_wanted| as_wanted.private_mode_of(path))
    }

    fn remove_emptied(&self, units: &[Unit]) {
        let gone = units
            .iter()
            .flat_map(|unit| &unit.paths)
            .filter(|path| self.now.get(path).is_some() && self.wanted.get(path).is_none());
        let above = gone.flat_map(|path| path.ancestors().skip(1));
        let above = above.filter(|folder| !folder.as_os_str().is_empty());
        let new: BTreeSet<&Path> = above
            .filter(|folder| (self.is_new_folder)(folder))
            .collect();
        self.remove_if_empty(new.into_iter());
    }

    fn remove_if_empty<'p>(&self, folders: impl Iterator<Item = &'p Path>) {
        let Ok(root) = Folder::open(self.root) else {
            return;
        };
        let mut folders: Vec<&Path> = folders.collect();
        folders.sort_by_key(|folder| Reverse(folder.components().count()));
        for folder in folders {
            if let Ok(place) = open_folder_of(&root, folder, None) {
                let _ = place.folder.remove_empty_folder(place.name);
            }
        }
    }

    fn forget_unused(&self, made: &mut Vec<PathBuf>) {
        self.remove_if_empty(made.iter().map(PathBuf::as_path));
        made.retain(|folder| self.root.join(folder).is_dir());
    }
}

fn copied<'a>(
    tree: &'a Tree,
    path: &Path,
    blobs: &'a Blobs,
) -> Result<Option<Copied<'a>>, Problem> {
    let Some(entry) = tree.get(path) else {
        return Ok(None);
    };
    let bytes = blobs
        .get(&entry.id)
        .ok_or_else(|| Problem::failed("tako can't read its copy"))?;
    Ok(Some(Copied { entry, bytes }))
}
