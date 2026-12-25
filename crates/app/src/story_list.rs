use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::SharedString;
use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::worktree::{ChangedFile, Watching, Worktree};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryFile {
    pub key: SharedString,
    pub worktree: PathBuf,
    pub repo: RepoId,
    pub arms: Vec<ArmId>,
    pub changed: ChangedFile,
    pub is_on_disk: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoneWorktree {
    pub is_plain: bool,
    pub key: SharedString,
    pub worktree: PathBuf,
    pub repo: RepoId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    File(StoryFile),
    Gone(GoneWorktree),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TooManyFiles {
    pub repo: RepoId,
    pub changed: u32,
    pub listed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilesRow {
    TooMany(TooManyFiles),
    File(usize),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineCounts {
    pub added: u32,
    pub removed: u32,
}

#[derive(Debug, Default)]
pub struct StoryList {
    entries: Vec<Entry>,
    places: HashMap<SharedString, usize>,
    rows: Vec<FilesRow>,
}

pub fn key_of(worktree: &Path, path: &str) -> SharedString {
    worktree.join(path).to_string_lossy().into_owned().into()
}

pub fn key_of_worktree(worktree: &Path) -> SharedString {
    worktree.to_string_lossy().into_owned().into()
}

impl Entry {
    pub fn key(&self) -> &SharedString {
        match self {
            Entry::File(file) => &file.key,
            Entry::Gone(gone) => &gone.key,
        }
    }

    pub fn repo(&self) -> &RepoId {
        match self {
            Entry::File(file) => &file.repo,
            Entry::Gone(gone) => &gone.repo,
        }
    }

    fn order(&self) -> (&RepoId, Option<&str>, &Path) {
        match self {
            Entry::File(file) => (&file.repo, Some(&file.changed.path), &file.worktree),
            Entry::Gone(gone) => (&gone.repo, None, &gone.worktree),
        }
    }
}

impl StoryFile {
    pub fn counts(&self) -> LineCounts {
        LineCounts {
            added: self.changed.added,
            removed: self.changed.removed,
        }
    }
}

impl StoryList {
    pub fn a_to_z<'a>(worktrees: impl IntoIterator<Item = &'a Worktree>) -> StoryList {
        let mut entries = Vec::new();
        let mut too_many = Vec::new();
        for worktree in worktrees {
            entries.extend(entries_of(worktree));
            too_many.extend(too_many_files(worktree));
        }
        entries.sort_by(|one, other| one.order().cmp(&other.order()));
        let places = entries
            .iter()
            .enumerate()
            .map(|(place, entry)| (entry.key().clone(), place))
            .collect();
        let rows = files_rows(&entries, &too_many);
        StoryList {
            entries,
            places,
            rows,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn keys(&self) -> impl Iterator<Item = &SharedString> {
        self.entries.iter().map(Entry::key)
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn files(&self) -> impl Iterator<Item = (&SharedString, &RepoId)> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::File(file) => Some((&file.key, &file.repo)),
            Entry::Gone(_) => None,
        })
    }

    pub fn place(&self, key: &SharedString) -> Option<usize> {
        self.places.get(key).copied()
    }

    pub fn entry(&self, key: &SharedString) -> Option<&Entry> {
        self.entries.get(self.place(key)?)
    }

    pub fn file(&self, key: &SharedString) -> Option<&StoryFile> {
        self.file_at(self.place(key)?)
    }

    pub fn file_at(&self, place: usize) -> Option<&StoryFile> {
        match self.entries.get(place)? {
            Entry::File(file) => Some(file),
            Entry::Gone(_) => None,
        }
    }

    pub fn file_in(&self, repo: &RepoId, path: &str, arm: &ArmId) -> Option<&StoryFile> {
        let mut files: Vec<&StoryFile> = self
            .entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::File(file) => Some(file),
                Entry::Gone(_) => None,
            })
            .filter(|file| file.repo == *repo && file.changed.path == path)
            .collect();
        files.sort_by_key(|file| !file.arms.contains(arm));
        files.first().copied()
    }

    pub fn rows(&self) -> &[FilesRow] {
        &self.rows
    }

    pub fn file_count(&self) -> u32 {
        self.rows.iter().fold(0, |count, row| match row {
            FilesRow::File(_) => count + 1,
            FilesRow::TooMany(files) => count + (files.changed - files.listed),
        })
    }

    pub fn line_counts(&self) -> Option<LineCounts> {
        let lists_every_file = self.rows.iter().all(|row| matches!(row, FilesRow::File(_)));
        if !lists_every_file || self.rows.is_empty() {
            return None;
        }
        let counts = self.entries.iter().filter_map(|entry| match entry {
            Entry::File(file) => Some(file.counts()),
            Entry::Gone(_) => None,
        });
        Some(counts.fold(LineCounts::default(), |all, file| LineCounts {
            added: all.added + file.added,
            removed: all.removed + file.removed,
        }))
    }
}

fn entries_of(worktree: &Worktree) -> Vec<Entry> {
    if worktree.watching == Watching::Gone {
        return vec![Entry::Gone(GoneWorktree {
            is_plain: worktree.since.is_some(),
            key: key_of_worktree(&worktree.worktree),
            worktree: worktree.worktree.clone(),
            repo: worktree.repo.clone(),
        })];
    }
    let files = worktree.files.iter().map(|changed| {
        Entry::File(StoryFile {
            key: key_of(&worktree.worktree, &changed.path),
            worktree: worktree.worktree.clone(),
            repo: worktree.repo.clone(),
            arms: worktree.arms.clone(),
            changed: changed.clone(),
            is_on_disk: !matches!(worktree.watching, Watching::Merged | Watching::PullRequest),
        })
    });
    files.collect()
}

fn too_many_files(worktree: &Worktree) -> Option<TooManyFiles> {
    if worktree.more_files == 0 || worktree.watching == Watching::Gone {
        return None;
    }
    let listed = u32::try_from(worktree.files.len()).unwrap_or(u32::MAX);
    Some(TooManyFiles {
        repo: worktree.repo.clone(),
        changed: listed.saturating_add(worktree.more_files),
        listed,
    })
}

fn files_rows(entries: &[Entry], too_many: &[TooManyFiles]) -> Vec<FilesRow> {
    let mut rows = Vec::with_capacity(entries.len());
    let mut repo = None;
    for (place, entry) in entries.iter().enumerate() {
        if matches!(entry, Entry::Gone(_)) {
            continue;
        }
        if repo != Some(entry.repo()) {
            repo = Some(entry.repo());
            let of_this_repo = too_many.iter().filter(|files| files.repo == *entry.repo());
            rows.extend(of_this_repo.cloned().map(FilesRow::TooMany));
        }
        rows.push(FilesRow::File(place));
    }
    rows
}

#[cfg(test)]
mod tests {
    use tako_protocol::types::SessionId;
    use tako_protocol::worktree::FileStatus;

    use super::*;

    fn changed(path: &str, added: u32, removed: u32) -> ChangedFile {
        ChangedFile {
            path: path.to_string(),
            old_path: None,
            status: FileStatus::Modified,
            added,
            removed,
            uncommitted: true,
            revision: 1,
        }
    }

    fn worktree(repo: &str, files: Vec<ChangedFile>) -> Worktree {
        Worktree {
            worktree: PathBuf::from(format!("/w/{repo}/writer")),
            session: SessionId("retry".to_string()),
            repo: RepoId(format!("github.com/acme/{repo}")),
            arms: vec![ArmId("writer".to_string())],
            branch: Some("tako/retry/writer".to_string()),
            since: None,
            base: "a".to_string(),
            head: "b".to_string(),
            files,
            more_files: 0,
            left_out: Vec::new(),
            more_left_out: 0,
            can_redo: false,
            can_be_a_repo: false,
            revision: 1,
            watching: Watching::Events,
            read_at: "2026-12-21T12:04:00Z".to_string(),
            failed: None,
        }
    }

    fn keys(list: &StoryList) -> Vec<&str> {
        list.keys().map(SharedString::as_str).collect()
    }

    #[test]
    fn a_merged_file_isnt_on_disk() {
        let live = worktree("api", vec![changed("a.ts", 1, 0)]);
        let merged = Worktree {
            watching: Watching::Merged,
            ..live.clone()
        };
        let is_on_disk = |worktree| {
            let list = StoryList::a_to_z(&[worktree]);
            list.file_at(0).unwrap().is_on_disk
        };
        assert!(is_on_disk(live));
        assert!(!is_on_disk(merged));
    }

    #[test]
    fn files_go_a_to_z_per_repo() {
        let list = StoryList::a_to_z(&[
            worktree("web", vec![changed("b.ts", 1, 0), changed("a.ts", 2, 1)]),
            worktree("api", vec![changed("z.ts", 4, 3)]),
        ]);
        assert_eq!(
            keys(&list),
            [
                "/w/api/writer/z.ts",
                "/w/web/writer/a.ts",
                "/w/web/writer/b.ts"
            ]
        );
        assert_eq!(list.file_count(), 3);
        let counts = LineCounts {
            added: 7,
            removed: 4,
        };
        assert_eq!(list.line_counts(), Some(counts));
    }

    #[test]
    fn the_same_path_in_two_repos_has_two_keys() {
        let list = StoryList::a_to_z(&[
            worktree("web", vec![changed("src/index.ts", 1, 0)]),
            worktree("api", vec![changed("src/index.ts", 1, 0)]),
        ]);
        let keys = keys(&list);
        assert_ne!(keys[0], keys[1]);
    }

    #[test]
    fn no_changed_files_have_no_counts() {
        let list = StoryList::a_to_z(&[worktree("api", Vec::new())]);
        assert!(list.is_empty());
        assert_eq!(list.file_count(), 0);
        assert_eq!(list.line_counts(), None);
    }

    #[test]
    fn a_gone_worktree_comes_before_the_files_of_its_repo() {
        let gone = Worktree {
            worktree: PathBuf::from("/w/web/tester"),
            watching: Watching::Gone,
            ..worktree("web", Vec::new())
        };
        let list = StoryList::a_to_z(&[
            worktree("web", vec![changed("a.ts", 4, 1)]),
            gone,
            worktree("api", vec![changed("z.ts", 1, 0)]),
        ]);
        assert_eq!(
            keys(&list),
            ["/w/api/writer/z.ts", "/w/web/tester", "/w/web/writer/a.ts"]
        );
        assert!(matches!(
            list.entry(&"/w/web/tester".into()),
            Some(Entry::Gone(_))
        ));
        assert_eq!(list.rows(), [FilesRow::File(0), FilesRow::File(2)]);
    }

    #[test]
    fn a_list_that_is_too_long_counts_every_file_but_no_lines() {
        let long = Worktree {
            more_files: 3_211,
            ..worktree("web", vec![changed("a.ts", 1, 0), changed("b.ts", 1, 0)])
        };
        let list = StoryList::a_to_z(&[long, worktree("api", vec![changed("z.ts", 1, 0)])]);
        let too_many = TooManyFiles {
            repo: RepoId("github.com/acme/web".to_string()),
            changed: 3_213,
            listed: 2,
        };
        assert_eq!(
            list.rows(),
            [
                FilesRow::File(0),
                FilesRow::TooMany(too_many),
                FilesRow::File(1),
                FilesRow::File(2)
            ]
        );
        assert_eq!(list.file_count(), 3_214);
        assert_eq!(list.line_counts(), None);
    }
}
