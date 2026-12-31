use std::fs;
use std::io::{self, Read};
use std::path::Path;

use tako_platform::files::Access;
use tako_protocol::note::Note;
use time::OffsetDateTime;

use super::file::{MAX_NOTE_BYTES, NoteFile};
use super::id;
use super::place::{self, Missing};
use crate::timestamp;

pub struct NoteOnDisk {
    pub bytes: Vec<u8>,
    pub changed_at: OffsetDateTime,
}

pub fn read(home: &Path, path_in_home: &str) -> io::Result<NoteOnDisk> {
    let place = place::find(home, path_in_home, Missing::IsAnError)?;
    let file = place.folder.open_file(&place.file, Access::Read)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_NOTE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(NoteOnDisk {
        bytes,
        changed_at: metadata.modified()?.into(),
    })
}

pub fn of(home: &Path, path_in_home: &str) -> io::Result<Note> {
    let on_disk = read(home, path_in_home)?;
    let path = fs::canonicalize(home)?.join(path_in_home);
    let read = NoteFile::of(&path, &on_disk.bytes);
    let (fields, error) = match read.fields {
        Ok(fields) => (Some(fields), None),
        Err(error) => (None, Some(error)),
    };
    let by = fields.as_ref().map(|fields| fields.by);
    let fields = fields.unwrap_or_default();
    let changed_at = on_disk.changed_at.replace_nanosecond(0);
    Ok(Note {
        note: id::of(path_in_home),
        path,
        title: read.title,
        first_words: read.first_words,
        by,
        name: fields.name,
        repo: fields.repo,
        code: fields.code,
        concepts: fields.concepts,
        session: fields.session,
        changed_at: changed_at.map(timestamp::of).unwrap_or_default(),
        error,
    })
}
