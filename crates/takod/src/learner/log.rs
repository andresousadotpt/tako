use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::PathBuf;

use time::OffsetDateTime;

use super::concepts::Key;
use super::events::{self, Happened, What};
use crate::json_lines::{self, Stamp};
use crate::trust::record::create_folder;

#[derive(Debug, Default)]
pub struct Log {
    path: PathBuf,
    events: Vec<Happened>,
    by_file: BTreeMap<String, Vec<usize>>,
    read_at: Option<Stamp>,
}

impl Log {
    pub fn read(path: PathBuf) -> Log {
        let read_at = json_lines::stamp_of(&path);
        let events = events::read(&path);
        let mut log = Log {
            path,
            read_at,
            ..Log::default()
        };
        events.into_iter().for_each(|happened| log.add(happened));
        log
    }

    pub fn has_changed_on_disk(&self) -> bool {
        json_lines::stamp_of(&self.path) != self.read_at
    }

    pub fn append(&mut self, happened: Happened) -> io::Result<()> {
        if self.has_changed_on_disk() {
            *self = Log::read(std::mem::take(&mut self.path));
        }
        self.path.parent().map(create_folder).transpose()?;
        json_lines::append(&self.path, &happened.event)?;
        self.read_at = json_lines::stamp_of(&self.path);
        self.add(happened);
        Ok(())
    }

    fn add(&mut self, happened: Happened) {
        let index = self.events.len();
        for file in &happened.event.files {
            if let What::Moved { to } = &happened.event.what {
                self.move_file(file, to);
            }
            let name = match &happened.event.what {
                What::Moved { to } => to,
                _ => file,
            };
            self.by_file.entry(name.clone()).or_default().push(index);
        }
        self.events.push(happened);
    }

    fn move_file(&mut self, from: &str, to: &str) {
        let Some(moved) = self.by_file.remove(from) else {
            return;
        };
        let own = self.by_file.entry(to.to_string()).or_default();
        own.extend(moved);
        own.sort_unstable();
    }

    pub fn files_in(&self, path: &str) -> Vec<&str> {
        let path = path.trim_end_matches('/');
        if path.is_empty() {
            return self.by_file.keys().map(String::as_str).collect();
        }
        if let Some((file, _)) = self.by_file.get_key_value(path) {
            return vec![file];
        }
        let folder = format!("{path}/");
        let inside = self.by_file.range(folder.clone()..);
        inside
            .map(|(file, _)| file.as_str())
            .take_while(|file| file.starts_with(&folder))
            .collect()
    }

    pub fn has_file(&self, file: &str) -> bool {
        self.by_file.contains_key(file)
    }

    pub fn saw_a_rewrite_since(&self, file: &str, start: OffsetDateTime) -> bool {
        let events = self.of_file(file);
        let mut rewrites = events.iter().filter(|own| own.event.what == What::Changed);
        rewrites
            .next_back()
            .is_some_and(|newest| newest.at >= start)
    }

    pub fn newest(&self) -> Option<OffsetDateTime> {
        self.events.iter().map(|happened| happened.at).max()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn everything(&self) -> Vec<&Happened> {
        self.events.iter().collect()
    }

    pub fn files_now(&self, happened: &Happened) -> Vec<String> {
        let mut files = happened.event.files.clone();
        for later in self.events.iter().filter(|own| own.at >= happened.at) {
            if let What::Moved { to } = &later.event.what {
                let moved = files
                    .iter_mut()
                    .filter(|file| later.event.files.contains(file));
                moved.for_each(|file| file.clone_from(to));
            }
        }
        files
    }

    pub fn files_since(&self, start: OffsetDateTime) -> Vec<&str> {
        let is_recent = |indexes: &Vec<usize>| {
            let newest = indexes.last().map(|index| &self.events[*index]);
            newest.is_some_and(|happened| happened.at >= start)
        };
        let recent = self
            .by_file
            .iter()
            .filter(|(_, indexes)| is_recent(indexes));
        recent.map(|(file, _)| file.as_str()).collect()
    }

    pub fn of_file(&self, file: &str) -> Vec<&Happened> {
        let indexes = self.by_file.get(file).into_iter().flatten();
        indexes.map(|index| &self.events[*index]).collect()
    }

    pub fn of_files(&self, files: &[&str]) -> Vec<&Happened> {
        let indexes = files.iter().filter_map(|file| self.by_file.get(*file));
        let once: BTreeSet<usize> = indexes.flatten().copied().collect();
        once.into_iter().map(|index| &self.events[index]).collect()
    }

    pub fn about_concept(&self, keys: &HashSet<Key>) -> impl Iterator<Item = &Happened> {
        let names_it = move |happened: &&Happened| {
            let mut concepts = happened.event.concepts.iter();
            concepts.any(|concept| keys.contains(&Key::of(concept)))
        };
        self.events.iter().filter(names_it)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use time::macros::datetime;

    use super::*;
    use crate::learner::events::{EVENTS_FILE, Outcome};
    use crate::learner::level::Standing;
    use crate::learner::test_events::{Story, sure};

    fn log_of(story: &Story, folder: &Path) -> Log {
        let mut log = Log::read(folder.join(EVENTS_FILE));
        for happened in &story.events {
            log.append(happened.clone()).unwrap();
        }
        log
    }

    fn story() -> Story {
        Story::starts(datetime!(2026-01-05 09:00 UTC))
    }

    fn level_of(log: &Log, file: &str) -> u8 {
        Standing::of(&log.of_file(file)).level
    }

    #[test]
    fn a_moved_file_keeps_its_level() {
        let temp = tempfile::tempdir().unwrap();
        let moved = story()
            .in_files(&["old.ts"])
            .then(sure(Outcome::Right))
            .next_task()
            .then(sure(Outcome::Right))
            .then(What::Moved {
                to: "new.ts".to_string(),
            });
        let log = log_of(&moved, temp.path());
        assert_eq!((level_of(&log, "old.ts"), level_of(&log, "new.ts")), (0, 2));
        assert_eq!(log.files_in(""), ["new.ts"]);
        let again = Log::read(temp.path().join(EVENTS_FILE));
        assert_eq!(level_of(&again, "new.ts"), 2);
    }

    #[test]
    fn a_folder_holds_its_files_and_not_its_neighbors() {
        let temp = tempfile::tempdir().unwrap();
        let files = ["src/a.ts", "src/lib/b.ts", "src-old/c.ts", "src.ts"];
        let log = log_of(&story().in_files(&files).then(What::Read), temp.path());
        assert_eq!(log.files_in("src/"), ["src/a.ts", "src/lib/b.ts"]);
        assert_eq!(log.files_in("src"), ["src/a.ts", "src/lib/b.ts"]);
        assert_eq!(log.files_in("src.ts"), ["src.ts"]);
        assert_eq!(log.files_in("").len(), 4);
        assert_eq!(log.of_files(&files).len(), 1);
    }

    #[test]
    fn an_edit_by_hand_counts_before_the_next_line() {
        let temp = tempfile::tempdir().unwrap();
        let mut log = log_of(&story().then(sure(Outcome::Right)), temp.path());
        fs::write(temp.path().join(EVENTS_FILE), "").unwrap();
        assert!(log.has_changed_on_disk());
        let read = story().then(What::Read).events.remove(0);
        log.append(read).unwrap();
        assert!(!log.has_changed_on_disk());
        assert_eq!(log.events.len(), 1);
    }
}
