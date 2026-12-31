use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::{fs, io};

use tako_platform::files::Folder;
use tako_protocol::note::{DeletedNote, NoteId};
use time::macros::format_description;
use time::{Date, Duration};

use super::place::{self, Missing};
use super::{NOTES, id};

const TRASH: &str = ".trash";
const DAYS_IT_STAYS: i64 = 30;
const EXTENSION: &str = ".md";

pub fn delete(home: &Path, note: &NoteId, today: Date) -> io::Result<DeletedNote> {
    let from = id::path_in_home(note).ok_or(io::ErrorKind::NotFound)?;
    let deleted = format!("{today}/{}{EXTENSION}", note.0);
    let to = format!("{NOTES}/{TRASH}/{deleted}");
    let given = move_it(home, &from, &to)?;
    let folder = deleted.rsplit_once('/').map_or("", |(folder, _)| folder);
    Ok(DeletedNote {
        deleted: format!("{folder}/{given}"),
    })
}

pub fn restore(home: &Path, deleted: &DeletedNote) -> io::Result<String> {
    let not_there = || io::Error::from(io::ErrorKind::NotFound);
    let (day, file) = deleted.deleted.split_once('/').ok_or_else(not_there)?;
    let name = file.strip_suffix(EXTENSION).ok_or_else(not_there)?;
    let to = id::path_in_home(&NoteId(name.to_string())).ok_or_else(not_there)?;
    if day_of(day).is_none() {
        return Err(not_there());
    }
    let from = format!("{NOTES}/{TRASH}/{}", deleted.deleted);
    let given = move_it(home, &from, &to)?;
    let folder = to.rsplit_once('/').map_or("", |(folder, _)| folder);
    Ok(format!("{folder}/{given}"))
}

pub fn remove_old(home: &Path, today: Date) -> io::Result<()> {
    let trash = home.join(NOTES).join(TRASH);
    let is_there = fs::symlink_metadata(&trash).is_ok_and(|trash| trash.is_dir());
    if !is_there {
        return Ok(());
    }
    for day in fs::read_dir(&trash)? {
        let day = day?;
        let is_a_folder = day.file_type()?.is_dir();
        let made_on = day.file_name().to_str().and_then(day_of);
        let is_old = made_on.is_some_and(|made_on| today - made_on > Duration::days(DAYS_IT_STAYS));
        if is_a_folder && is_old {
            fs::remove_dir_all(day.path())?;
        }
    }
    Ok(())
}

fn day_of(name: &str) -> Option<Date> {
    Date::parse(name, format_description!("[year]-[month]-[day]")).ok()
}

fn move_it(home: &Path, from: &str, to: &str) -> io::Result<String> {
    let from = place::find(home, from, Missing::IsAnError)?;
    let to = place::find(home, to, Missing::IsMade)?;
    let name = move_to_a_free_name(&from.folder, &from.file, &to.folder, &to.file)?;
    from.folder.flush().ok();
    to.folder.flush().ok();
    Ok(name.to_string_lossy().into_owned())
}

fn move_to_a_free_name(
    from: &Folder,
    file: &OsStr,
    into: &Folder,
    wanted: &OsStr,
) -> io::Result<OsString> {
    let stem = Path::new(wanted).file_stem().unwrap_or_default();
    let stem = stem.to_string_lossy();
    let numbered = (2..).map(|number| OsString::from(format!("{stem}-{number}{EXTENSION}")));
    for name in std::iter::once(wanted.to_os_string()).chain(numbered) {
        match from.move_to_a_free_name(file, into, &name) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            moved => return moved.map(|()| name),
        }
    }
    unreachable!("the names never end")
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;
    use time::macros::date;

    use super::*;

    const TODAY: Date = date!(2026 - 12 - 29);

    struct Home(TempDir);

    impl Home {
        fn new() -> Home {
            let home = tempfile::tempdir().unwrap();
            fs::create_dir(home.path().join(NOTES)).unwrap();
            Home(home)
        }

        fn path(&self) -> &Path {
            self.0.path()
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.path().join(NOTES).join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn read(&self, path: &str) -> Option<String> {
            fs::read_to_string(self.path().join(NOTES).join(path)).ok()
        }

        fn delete(&self, note: &str) -> DeletedNote {
            delete(self.path(), &NoteId(note.to_string()), TODAY).unwrap()
        }
    }

    #[test]
    fn a_deleted_note_goes_to_a_folder_of_its_day_and_comes_back() {
        let home = Home::new();
        home.write("ideas/keys.md", "one");
        let deleted = home.delete("ideas/keys");
        assert_eq!(deleted.deleted, "2026-12-29/ideas/keys.md");
        assert_eq!(home.read("ideas/keys.md"), None);
        assert_eq!(home.read(".trash/2026-12-29/ideas/keys.md").unwrap(), "one");
        let back = restore(home.path(), &deleted).unwrap();
        assert_eq!(back, "notes/ideas/keys.md");
        assert_eq!(home.read("ideas/keys.md").unwrap(), "one");
    }

    #[test]
    fn a_name_in_use_gets_a_number_both_ways() {
        let home = Home::new();
        home.write("keys.md", "one");
        let first = home.delete("keys");
        home.write("keys.md", "two");
        let second = home.delete("keys");
        assert_eq!(second.deleted, "2026-12-29/keys-2.md");
        home.write("keys.md", "three");
        assert_eq!(restore(home.path(), &first).unwrap(), "notes/keys-2.md");
        assert_eq!(home.read("keys.md").unwrap(), "three");
        assert_eq!(home.read("keys-2.md").unwrap(), "one");
    }

    #[test]
    fn nothing_moves_out_of_the_notes_folder() {
        let home = Home::new();
        fs::write(home.path().join("settings.yaml"), "mine").unwrap();
        for note in ["../settings", ".trash/a", ""] {
            assert!(delete(home.path(), &NoteId(note.to_string()), TODAY).is_err());
        }
        for deleted in [
            "../keys.md",
            "2026-12-29/../../../settings.md",
            "today/a.md",
        ] {
            let deleted = DeletedNote {
                deleted: deleted.to_string(),
            };
            assert!(restore(home.path(), &deleted).is_err());
        }
    }

    #[test]
    fn a_note_behind_a_link_to_a_folder_stays_where_it_is() {
        let home = Home::new();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("a.md"), "not a note").unwrap();
        let link = home.path().join(NOTES).join("linked");
        std::os::unix::fs::symlink(outside.path(), link).unwrap();
        let note = NoteId("linked/a".to_string());
        assert!(delete(home.path(), &note, TODAY).is_err());
        assert!(outside.path().join("a.md").exists());
    }

    #[test]
    fn a_day_goes_after_more_than_thirty_days() {
        let home = Home::new();
        remove_old(home.path(), TODAY).unwrap();
        for day in ["2026-11-28", "2026-11-29", "2026-12-29", "keep-me"] {
            home.write(&format!(".trash/{day}/a.md"), "text");
        }
        remove_old(home.path(), TODAY).unwrap();
        assert_eq!(home.read(".trash/2026-11-28/a.md"), None);
        for day in ["2026-11-29", "2026-12-29", "keep-me"] {
            assert!(home.read(&format!(".trash/{day}/a.md")).is_some(), "{day}");
        }
    }
}
