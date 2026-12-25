use std::ffi::OsStr;
use std::fs::File;
use std::io;

use tako_platform::files::{Folder, Found, Mode};

use super::CantMake;
use super::gitignore::read_all;

pub struct Aside<'a> {
    folder: &'a Folder,
    name: &'static str,
    file: File,
    is_used: bool,
}

pub struct Replaced<'a> {
    folder: &'a Folder,
    name: &'static str,
    aside: &'static str,
    had_one: bool,
    is_kept: bool,
}

impl<'a> Aside<'a> {
    pub fn make(folder: &'a Folder, name: &'static str, mode: Mode) -> io::Result<Aside<'a>> {
        Ok(Aside {
            file: folder.create_file_with(OsStr::new(name), mode)?,
            folder,
            name,
            is_used: false,
        })
    }

    pub fn file(&self) -> &File {
        &self.file
    }

    pub fn take_the_place_of(
        mut self,
        name: &'static str,
        before: Option<&[u8]>,
    ) -> Result<Replaced<'a>, CantMake> {
        let (old, new) = (OsStr::new(name), OsStr::new(self.name));
        match before {
            Some(_) => self.folder.swap(new, old)?,
            None => match self.folder.rename_to_a_free_name(new, old) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    return Err(CantMake::Changed);
                }
                renamed => renamed?,
            },
        }
        self.is_used = true;
        let replaced = Replaced {
            folder: self.folder,
            name,
            aside: self.name,
            had_one: before.is_some(),
            is_kept: false,
        };
        let taken_out = match self.folder.find(new)? {
            Found::File(file) => Some(read_all(file)?),
            Found::Nothing | Found::Link(_) | Found::Other => None,
        };
        if taken_out.as_deref() != before {
            return Err(CantMake::Changed);
        }
        Ok(replaced)
    }
}

impl Drop for Aside<'_> {
    fn drop(&mut self) {
        if !self.is_used {
            remove(self.folder, self.name);
        }
    }
}

impl Replaced<'_> {
    pub fn keep(mut self) {
        self.is_kept = true;
        if self.had_one {
            remove(self.folder, self.aside);
        }
    }

    fn put_back(&self) {
        if !self.had_one {
            remove(self.folder, self.name);
            return;
        }
        let swapped = self
            .folder
            .swap(OsStr::new(self.aside), OsStr::new(self.name));
        match swapped {
            Ok(()) => remove(self.folder, self.aside),
            Err(error) => tracing::warn!(%error, name = self.name, "can't put a file back"),
        }
    }
}

impl Drop for Replaced<'_> {
    fn drop(&mut self) {
        if !self.is_kept {
            self.put_back();
        }
    }
}

fn remove(folder: &Folder, name: &str) {
    if let Err(error) = folder.remove(OsStr::new(name)) {
        tracing::warn!(%error, name, "can't remove a file tako made");
    }
}
