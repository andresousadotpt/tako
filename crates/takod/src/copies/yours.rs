use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tako_protocol::arm::ArmId;

use super::record::{self, Record};
use super::{CantSave, Copies, tree};
use crate::git::changes;
use crate::sessions::file::LastWrite;

const COMMIT: u8 = b'c';
const ARM: u8 = b'a';
const PATH: u8 = b'p';

type AfterArm = BTreeMap<PathBuf, ArmId>;

#[derive(Debug, Clone, Copy)]
pub struct Written<'a> {
    pub base: &'a str,
    pub first_arm: &'a ArmId,
    pub last_write: Option<&'a LastWrite>,
}

#[derive(Debug, Clone, Copy)]
pub struct Turn<'a> {
    pub before: &'a str,
    pub after: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
struct YourFiles {
    commit: String,
    after_arm: AfterArm,
}

struct Known<'a> {
    files: AfterArm,
    until: &'a str,
    last_arm: &'a ArmId,
}

impl Copies {
    pub fn keep_yours(&self, written: Written, turn: Turn) -> Result<(), CantSave> {
        let _alone = self.one_at_a_time();
        let mut yours = self.yours_at(written, turn.before)?;
        if !yours.is_empty() {
            let before = self.changed(written.base, turn.before)?;
            yours.retain(|path, _| before.contains(path));
            self.follow_renames(&mut yours, turn)?;
        }
        let files = YourFiles {
            commit: turn.after.to_string(),
            after_arm: yours,
        };
        Ok(files.write(&self.store.yours())?)
    }

    fn follow_renames(&self, yours: &mut AfterArm, turn: Turn) -> Result<(), CantSave> {
        for change in changes::between(self.git(), &self.folder, turn.before, turn.after)? {
            let old = change.old_path.map(PathBuf::from);
            if let Some(arm) = old.and_then(|old| yours.get(&old).cloned()) {
                yours.entry(PathBuf::from(change.path)).or_insert(arm);
            }
        }
        Ok(())
    }

    pub(super) fn yours_at(&self, written: Written, now: &str) -> Result<AfterArm, CantSave> {
        let known = self.known(written);
        let mut yours = known.files;
        for path in self.changed(known.until, now)? {
            yours.entry(path).or_insert_with(|| known.last_arm.clone());
        }
        Ok(yours)
    }

    fn known<'a>(&self, written: Written<'a>) -> Known<'a> {
        let last = written.last_write.and_then(|last| {
            let files = YourFiles::read(&self.store.yours(), &last.commit)?;
            self.store.has(&last.commit).then_some((last, files))
        });
        match last {
            Some((last, files)) => Known {
                files: files.after_arm,
                until: &last.commit,
                last_arm: &last.arm,
            },
            None => Known {
                files: AfterArm::new(),
                until: written.base,
                last_arm: written.first_arm,
            },
        }
    }

    fn changed(&self, from: &str, to: &str) -> Result<tree::Paths, CantSave> {
        Ok(tree::changed_paths(self.git(), &self.folder, from, to)?)
    }
}

pub fn one_arm(first_arm: &ArmId, mut after: impl Iterator<Item = ArmId>) -> ArmId {
    match after.next() {
        Some(arm) if after.all(|other| other == arm) => arm,
        _ => first_arm.clone(),
    }
}

impl YourFiles {
    fn read(place: &Path, commit: &str) -> Option<YourFiles> {
        let bytes = fs::read(place).ok()?;
        YourFiles::parse(&bytes).filter(|read| read.commit == commit)
    }

    fn write(&self, place: &Path) -> io::Result<()> {
        let mut by_arm: BTreeMap<&str, Vec<&Path>> = BTreeMap::new();
        for (path, arm) in &self.after_arm {
            by_arm.entry(&arm.0).or_default().push(path);
        }
        let mut record = Record::default();
        record.add(COMMIT, self.commit.as_bytes());
        for (arm, paths) in by_arm {
            record.add(ARM, arm.as_bytes());
            for path in paths {
                record.add_path(PATH, path);
            }
        }
        record.write(place)
    }

    fn parse(bytes: &[u8]) -> Option<YourFiles> {
        let (mut commit, mut arm) = (None, None);
        let mut after_arm = AfterArm::new();
        for (kind, value) in record::lines(bytes)? {
            match kind {
                COMMIT => commit = Some(record::text(value)?.to_string()),
                ARM => arm = Some(ArmId(record::text(value)?.to_string())),
                PATH => drop(after_arm.insert(record::path(value), arm.clone()?)),
                _ => return None,
            }
        }
        Some(YourFiles {
            commit: commit?,
            after_arm,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_wrote_and_only_for_its_commit() {
        let arm = |name: &str| ArmId(name.to_string());
        let written = YourFiles {
            commit: "9f2c1e0".to_string(),
            after_arm: BTreeMap::from([
                (PathBuf::from("a\nb"), arm("writer-2")),
                (PathBuf::from("notes.md"), arm("writer-1")),
                (PathBuf::from("week-1/tree.md"), arm("writer-2")),
            ]),
        };
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("yours");
        written.write(&place).unwrap();
        assert_eq!(YourFiles::read(&place, "9f2c1e0"), Some(written));
        assert_eq!(YourFiles::read(&place, "0000000"), None);
        for broken in ["", "c9f2c1e0", "c9f2c1e0\0pnotes.md\0", "c9f2c1e0\0?\0"] {
            fs::write(&place, broken).unwrap();
            assert_eq!(YourFiles::read(&place, "9f2c1e0"), None, "{broken:?}");
        }
    }

    #[test]
    fn names_one_arm_or_the_first_one() {
        let arm = |name: &str| ArmId(name.to_string());
        let first = arm("writer-1");
        let named = |arms: &[&str]| one_arm(&first, arms.iter().map(|name| arm(name)));
        assert_eq!(named(&["writer-2", "writer-2"]), arm("writer-2"));
        assert_eq!(named(&["writer-2", "writer-3"]), first);
        assert_eq!(named(&[]), first);
    }
}
