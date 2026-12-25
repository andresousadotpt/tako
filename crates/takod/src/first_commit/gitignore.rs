use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use tako_platform::files::{Folder, Found, Mode, copy_permissions};

use super::CantMake;
use super::files::{FolderFiles, GITIGNORE, KeptOut, KeptOutBecause};
use super::replaced::{Aside, Replaced};

const NEW_FILE: Mode = 0o666;
const ASIDE: &str = ".gitignore.tako-new";
const NEEDS_A_BACKSLASH: &[u8] = b"\\*?[";
const LINE_ENDS: &[u8] = b"\n\r";
const ANY_ONE_BYTE: u8 = b'?';

pub struct Gitignore {
    before: Option<File>,
    text_before: Vec<u8>,
    pub text: Vec<u8>,
}

pub fn lines(files: &FolderFiles, leave_out: &[String]) -> Vec<u8> {
    let is_left_out = |row: &String| leave_out.contains(row);
    let mut left_out: Vec<(PathBuf, bool)> = Vec::new();
    for file in files
        .files
        .iter()
        .filter(|file| is_left_out(&file.row_path()))
    {
        left_out.push(match file.top_folder().filter(|_| file.why_not.is_none()) {
            Some(top) => (top.to_path_buf(), true),
            None => (file.path.clone(), false),
        });
    }
    let (made_by_tools, others): (Vec<&KeptOut>, Vec<&KeptOut>) = files
        .kept_out
        .iter()
        .partition(|one| one.why == KeptOutBecause::MadeByTools);
    left_out.extend(others.iter().map(|one| (one.path.clone(), one.is_folder)));
    left_out.sort();
    left_out.dedup();
    let folders: Vec<PathBuf> = left_out
        .iter()
        .filter(|(_, is_folder)| *is_folder)
        .map(|(path, _)| path.clone())
        .collect();
    let is_covered = |path: &Path| {
        let mut above = path.ancestors().skip(1);
        above.any(|folder| folders.iter().any(|one| one == folder))
    };
    let mut lines: Vec<Vec<u8>> = left_out
        .iter()
        .filter(|(path, _)| !is_covered(path))
        .map(|(path, is_folder)| line(path, *is_folder))
        .collect();
    let mut names: Vec<Vec<u8>> = made_by_tools.iter().map(|one| tool_line(one)).collect();
    names.sort();
    names.dedup();
    lines.append(&mut names);
    lines.concat()
}

fn tool_line(made: &KeptOut) -> Vec<u8> {
    let name = made.path.file_name().unwrap_or_default().as_bytes();
    let slash: &[u8] = if made.is_folder { b"/" } else { b"" };
    [name, slash, b"\n"].concat()
}

fn line(path: &Path, is_folder: bool) -> Vec<u8> {
    let mut line = vec![b'/'];
    for byte in path.as_os_str().as_bytes() {
        if LINE_ENDS.contains(byte) {
            line.push(ANY_ONE_BYTE);
            continue;
        }
        if NEEDS_A_BACKSLASH.contains(byte) {
            line.push(b'\\');
        }
        line.push(*byte);
    }
    if is_folder {
        line.push(b'/');
    } else if line.last() == Some(&b' ') {
        line.pop();
        line.extend(b"\\ ");
    }
    line.push(b'\n');
    line
}

impl Gitignore {
    pub fn with(root: &Folder, lines: &[u8]) -> Result<Option<Gitignore>, CantMake> {
        if lines.is_empty() {
            return Ok(None);
        }
        let mut before = match root.find(OsStr::new(GITIGNORE))? {
            Found::Nothing => None,
            Found::File(file) => Some(file),
            Found::Link(_) | Found::Other => return Err(CantMake::GitignoreIsNoFile),
        };
        let mut text_before = Vec::new();
        if let Some(before) = &mut before {
            before.read_to_end(&mut text_before)?;
        }
        let mut text = text_before.clone();
        if text.last().is_some_and(|last| *last != b'\n') {
            text.push(b'\n');
        }
        text.extend(lines);
        Ok(Some(Gitignore {
            before,
            text_before,
            text,
        }))
    }

    pub fn write<'a>(&self, root: &'a Folder) -> Result<Replaced<'a>, CantMake> {
        let aside = Aside::make(root, ASIDE, NEW_FILE)?;
        aside.file().write_all(&self.text)?;
        if let Some(before) = &self.before {
            copy_permissions(before, aside.file())?;
        }
        let before = self.before.as_ref().map(|_| self.text_before.as_slice());
        aside.take_the_place_of(GITIGNORE, before)
    }
}

pub fn read_all(mut file: File) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(path: &str, is_folder: bool) -> String {
        String::from_utf8(line(Path::new(path), is_folder)).unwrap()
    }

    #[test]
    fn a_name_is_never_a_pattern() {
        let names = [
            ("notes.md", "/notes.md\n"),
            ("a b", "/a b\n"),
            ("#a", "/#a\n"),
            ("!a", "/!a\n"),
            (" a", "/ a\n"),
            ("a*", "/a\\*\n"),
            ("a?", "/a\\?\n"),
            ("[a]", "/\\[a]\n"),
            ("a\\b", "/a\\\\b\n"),
            ("a ", "/a\\ \n"),
            ("a\nb", "/a?b\n"),
            ("a\r", "/a?\n"),
        ];
        for (name, expected) in names {
            assert_eq!(shown(name, false), expected);
        }
        assert_eq!(shown("a ", true), "/a /\n");
    }
}
