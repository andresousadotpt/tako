use std::collections::HashMap;
use std::fs::{Metadata, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tako_protocol::language_server::{EditBase, MAX_TEXT_BYTES};

use super::cant_edit::{CantEdit, NotAllowed};
use crate::language_servers::texts::OpenText;
use crate::trust::digest::bytes_hash;

const CLOCK_STEP: Duration = Duration::from_millis(20);
const BYTE_ORDER_MARK: char = '\u{feff}';

#[derive(Debug, Clone)]
pub struct KnownTexts {
    noted: Duration,
    open: HashMap<PathBuf, OpenText>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownText {
    pub base: EditBase,
    pub text: Arc<str>,
}

impl KnownTexts {
    pub fn now(open: Vec<(PathBuf, OpenText)>) -> KnownTexts {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        KnownTexts {
            noted: now.unwrap_or_default().saturating_sub(CLOCK_STEP),
            open: open.into_iter().collect(),
        }
    }

    pub fn open(&self, file: &Path) -> Option<&OpenText> {
        self.open.get(file)
    }

    pub fn of(&self, file: &Path) -> Result<KnownText, CantEdit> {
        if let Some(open) = self.open.get(file) {
            return Ok(KnownText {
                base: EditBase::Version(open.document.version),
                text: Arc::clone(&open.document.text),
            });
        }
        let not_a_text = || CantEdit::NotAllowed {
            why: NotAllowed::NotAText,
            path: file.to_path_buf(),
            files: 1,
        };
        let (bytes, changed) = read(file).map_err(|_| not_a_text())?;
        if changed >= self.noted {
            return Err(CantEdit::Changed(file.to_path_buf()));
        }
        let hash = bytes_hash(&bytes);
        let text = String::from_utf8(bytes).map_err(|_| not_a_text())?;
        Ok(KnownText {
            base: EditBase::Hash(hash),
            text: Arc::from(text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(&text)),
        })
    }

    pub fn are_still(&self, now: &[(PathBuf, OpenText)]) -> bool {
        let is_the_same = |(file, now): &(PathBuf, OpenText)| {
            self.open.get(file).is_some_and(|then| {
                then.opening == now.opening && then.document.version == now.document.version
            })
        };
        self.open.len() == now.len() && now.iter().all(is_the_same)
    }
}

fn read(file: &Path) -> io::Result<(Vec<u8>, Duration)> {
    let never_wait_or_follow_a_link = libc::O_NONBLOCK | libc::O_NOFOLLOW;
    let mut opened = OpenOptions::new()
        .read(true)
        .custom_flags(never_wait_or_follow_a_link)
        .open(file)?;
    if !opened.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::new();
    let limit = MAX_TEXT_BYTES as u64 + 1;
    opened.by_ref().take(limit).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_TEXT_BYTES {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok((bytes, last_change(&opened.metadata()?)))
}

fn last_change(metadata: &Metadata) -> Duration {
    let seconds = u64::try_from(metadata.ctime()).unwrap_or_default();
    let nanos = u32::try_from(metadata.ctime_nsec()).unwrap_or_default();
    Duration::new(seconds, nanos)
}
