use std::collections::{HashMap, HashSet};
use std::slice;

use gpui::SharedString;
use tako_protocol::storage::RepoId;
use tako_protocol::story::{DiffStory, StoryEntry};
use tako_terminal::visible;

use crate::story_list::{self, Entry, StoryList};

const WHY: &str = "why";
const MERGE_ORDER: &str = "merge-order";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Why,
    MainChange,
    SideEffects,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Why {
        number: usize,
    },
    Heading {
        number: usize,
        section: Section,
    },
    SideEffect {
        repo: RepoId,
        what: SharedString,
        files: Vec<SharedString>,
        is_open: bool,
    },
    Entry {
        entry: SharedString,
        fold: Fold,
    },
    MergeOrder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fold {
    AlwaysOpen,
    Open,
    Closed,
}

#[derive(Debug, Default)]
pub struct StoryOrder {
    rows: Vec<(SharedString, Row)>,
    places: HashMap<SharedString, usize>,
    row_of_entry: HashMap<SharedString, usize>,
}

pub struct Told<'a> {
    pub story: &'a DiffStory,
    pub repos: &'a [RepoId],
    pub opened: &'a HashSet<SharedString>,
}

struct SideEffect {
    repo: RepoId,
    what: Option<SharedString>,
    files: Vec<SharedString>,
}

struct Sections {
    main: Vec<SharedString>,
    side_effects: Vec<SideEffect>,
}

impl Fold {
    fn of(is_open: bool) -> Fold {
        if is_open { Fold::Open } else { Fold::Closed }
    }

    pub fn shows_lines(self) -> bool {
        self != Fold::Closed
    }
}

impl StoryOrder {
    pub fn a_to_z(list: &StoryList) -> StoryOrder {
        let mut order = StoryOrder::default();
        for entry in list.keys() {
            order.push_entry(entry, Fold::AlwaysOpen);
        }
        order
    }

    pub fn of_story(list: &StoryList, told: &Told) -> StoryOrder {
        match Sections::of(list, told) {
            Some(sections) => StoryOrder::of_sections(sections, told),
            None => StoryOrder::a_to_z(list),
        }
    }

    fn of_sections(sections: Sections, told: &Told) -> StoryOrder {
        let mut order = StoryOrder::default();
        let mut number = 1;
        if !told.story.why.is_empty() {
            order.push(WHY.into(), Row::Why { number });
            number += 1;
        }
        if !sections.main.is_empty() {
            order.push_heading(number, Section::MainChange);
            number += 1;
        }
        for entry in &sections.main {
            order.push_entry(entry, Fold::AlwaysOpen);
        }
        if !sections.side_effects.is_empty() {
            order.push_heading(number, Section::SideEffects);
        }
        for side_effect in sections.side_effects {
            order.push_side_effect(side_effect, told.opened);
        }
        order
    }

    pub fn push_merge_order(&mut self) {
        self.push(MERGE_ORDER.into(), Row::MergeOrder);
    }

    fn push_heading(&mut self, number: usize, section: Section) {
        let key = format!("heading:{section:?}");
        self.push(key.into(), Row::Heading { number, section });
    }

    fn push_side_effect(&mut self, side_effect: SideEffect, opened: &HashSet<SharedString>) {
        let SideEffect { repo, what, files } = side_effect;
        let (Some(what), Some(first)) = (what, files.first()) else {
            for file in &files {
                self.push_entry(file, Fold::of(opened.contains(file)));
            }
            return;
        };
        let key: SharedString = format!("side-effect:{first}").into();
        let is_open = files.iter().any(|file| opened.contains(file));
        let row = Row::SideEffect {
            repo,
            what,
            files: files.clone(),
            is_open,
        };
        let place = self.push(key, row);
        for file in &files {
            if is_open {
                self.push_entry(file, Fold::AlwaysOpen);
            } else {
                self.row_of_entry.insert(file.clone(), place);
            }
        }
    }

    fn push_entry(&mut self, entry: &SharedString, fold: Fold) {
        let row = Row::Entry {
            entry: entry.clone(),
            fold,
        };
        let place = self.push(row_key(entry), row);
        self.row_of_entry.insert(entry.clone(), place);
    }

    fn push(&mut self, key: SharedString, row: Row) -> usize {
        let place = self.rows.len();
        self.places.insert(key.clone(), place);
        self.rows.push((key, row));
        place
    }

    pub fn row(&self, key: &str) -> Option<&Row> {
        let (_, row) = &self.rows[*self.places.get(key)?];
        Some(row)
    }

    pub fn first_row(&self) -> Option<&SharedString> {
        self.rows.first().map(|(key, _)| key)
    }

    pub fn rows(&self) -> impl Iterator<Item = (&SharedString, &Row)> {
        self.rows.iter().map(|(key, row)| (key, row))
    }

    pub fn row_that_holds(&self, entry: &str) -> Option<&SharedString> {
        let (key, _) = &self.rows[*self.row_of_entry.get(entry)?];
        Some(key)
    }

    pub fn row_like(&self, row: &str, before: &StoryOrder) -> Option<&SharedString> {
        if let Some((key, _)) = self.places.get_key_value(row) {
            return Some(key);
        }
        let row = before.row(row)?;
        let mut files = row.files().iter();
        if let Row::SideEffect { .. } = row {
            return files.find_map(|file| self.side_effect_of(file));
        }
        files.find_map(|file| self.row_that_holds(file))
    }

    fn side_effect_of(&self, file: &SharedString) -> Option<&SharedString> {
        let holds_it =
            |row: &Row| matches!(row, Row::SideEffect { files, .. } if files.contains(file));
        let mut rows = self.rows.iter();
        let (key, _) = rows.find(|(_, row)| holds_it(row))?;
        Some(key)
    }

    pub fn files_of_open_side_effects(&self) -> impl Iterator<Item = &SharedString> {
        self.rows
            .iter()
            .filter(|(_, row)| matches!(row, Row::SideEffect { is_open: true, .. }))
            .flat_map(|(_, row)| row.files())
    }

    pub fn shows_lines_of(&self, entry: &str) -> bool {
        let row = self.row_that_holds(entry).and_then(|key| self.row(key));
        matches!(row, Some(Row::Entry { fold, .. }) if fold.shows_lines())
    }

    pub fn has_the_same_rows_as(&self, other: &StoryOrder) -> bool {
        let rows = |order: &StoryOrder| -> Vec<(SharedString, bool)> {
            let shown = |(key, row): (&SharedString, &Row)| (key.clone(), row.shows_lines());
            order.rows().map(shown).collect()
        };
        rows(self) == rows(other)
    }
}

fn row_key(entry: &str) -> SharedString {
    format!("row:{entry}").into()
}

impl Row {
    pub fn files(&self) -> &[SharedString] {
        match self {
            Row::SideEffect { files, .. } => files,
            Row::Entry { entry, .. } => slice::from_ref(entry),
            Row::Why { .. } | Row::Heading { .. } | Row::MergeOrder => &[],
        }
    }

    pub fn is_open(&self) -> bool {
        match self {
            Row::SideEffect { is_open, .. } => *is_open,
            _ => self.shows_lines(),
        }
    }

    fn shows_lines(&self) -> bool {
        matches!(self, Row::Entry { fold, .. } if fold.shows_lines())
    }
}

impl Sections {
    fn of(list: &StoryList, told: &Told) -> Option<Sections> {
        let mut left_over: HashSet<&SharedString> = list.files().map(|(entry, _)| entry).collect();
        let mut listed_files = |entry: &StoryEntry| -> Vec<SharedString> {
            let keys = entry.paths.iter();
            keys.map(|path| story_list::key_of(&entry.worktree, path))
                .filter(|key| left_over.remove(key))
                .collect()
        };
        let main: Vec<SharedString> = told.story.main.iter().flat_map(&mut listed_files).collect();
        let mut side_effects: Vec<SideEffect> = told
            .story
            .side_effects
            .iter()
            .map(|entry| SideEffect {
                repo: entry.repo.clone(),
                what: entry.what.as_deref().map(|what| visible(what).into()),
                files: listed_files(entry),
            })
            .filter(|side_effect| !side_effect.files.is_empty())
            .collect();
        if main.is_empty() && side_effects.is_empty() {
            return None;
        }
        side_effects.extend(
            list.files()
                .filter(|(entry, _)| left_over.contains(entry))
                .map(|(entry, repo)| SideEffect {
                    repo: repo.clone(),
                    what: None,
                    files: vec![entry.clone()],
                }),
        );
        let main = with_gone_worktrees(main, list, told.repos);
        Some(Sections { main, side_effects })
    }
}

fn with_gone_worktrees(
    mut main: Vec<SharedString>,
    list: &StoryList,
    repos: &[RepoId],
) -> Vec<SharedString> {
    let gone: Vec<&Entry> = list
        .entries()
        .iter()
        .filter(|entry| matches!(entry, Entry::Gone(_)))
        .collect();
    let rank = |repo: &RepoId| repos.iter().position(|listed| listed == repo);
    for entry in gone.into_iter().rev() {
        let repo_at = |key: &SharedString| list.entry(key).map(Entry::repo);
        let of_its_repo = main
            .iter()
            .position(|key| repo_at(key) == Some(entry.repo()));
        let of_a_later_repo = || {
            main.iter()
                .position(|key| repo_at(key).and_then(rank) > rank(entry.repo()))
        };
        let place = of_its_repo.or_else(of_a_later_repo).unwrap_or(main.len());
        main.insert(place, entry.key().clone());
    }
    main
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::story::{Why, WhyFrom};
    use tako_protocol::types::SessionId;
    use tako_protocol::worktree::{ChangedFile, FileStatus, Watching, Worktree};

    use super::*;

    fn repo(name: &str) -> RepoId {
        RepoId(format!("github.com/acme/{name}"))
    }

    fn worktree(name: &str, paths: &[&str], watching: Watching) -> Worktree {
        let changed = |path: &&str| ChangedFile {
            path: path.to_string(),
            old_path: None,
            status: FileStatus::Modified,
            added: 1,
            removed: 0,
            uncommitted: true,
            revision: 1,
        };
        Worktree {
            worktree: PathBuf::from(format!("/w/{name}")),
            session: SessionId("retry".to_string()),
            repo: repo(name),
            arms: Vec::new(),
            branch: Some("tako/retry".to_string()),
            since: None,
            base: "a".to_string(),
            head: "b".to_string(),
            files: paths.iter().map(changed).collect(),
            more_files: 0,
            left_out: Vec::new(),
            more_left_out: 0,
            can_redo: false,
            can_be_a_repo: false,
            revision: 1,
            watching,
            read_at: "2026-12-21T12:04:00Z".to_string(),
            failed: None,
        }
    }

    fn changed(name: &str, paths: &[&str]) -> Worktree {
        worktree(name, paths, Watching::Events)
    }

    fn gone(name: &str) -> Worktree {
        worktree(name, &[], Watching::Gone)
    }

    fn entry(name: &str, what: Option<&str>, paths: &[&str]) -> StoryEntry {
        StoryEntry {
            repo: repo(name),
            worktree: PathBuf::from(format!("/w/{name}")),
            what: what.map(str::to_string),
            paths: paths.iter().map(ToString::to_string).collect(),
        }
    }

    fn story(main: Vec<StoryEntry>, side_effects: Vec<StoryEntry>) -> DiffStory {
        DiffStory {
            main,
            side_effects,
            ..DiffStory::default()
        }
    }

    fn shown_with(worktrees: &[Worktree], story: &DiffStory, opened: &[&str]) -> Vec<String> {
        let opened = opened.iter().map(|key| key.to_string().into()).collect();
        let told = Told {
            story,
            repos: &[repo("sync"), repo("web"), repo("api")],
            opened: &opened,
        };
        let order = StoryOrder::of_story(&StoryList::a_to_z(worktrees), &told);
        order.rows().map(|(_, row)| text_of(row)).collect()
    }

    fn shown(worktrees: &[Worktree], story: &DiffStory) -> Vec<String> {
        shown_with(worktrees, story, &[])
    }

    fn text_of(row: &Row) -> String {
        match row {
            Row::Why { number } => format!("{number} why"),
            Row::Heading { number, section } => format!("{number} {section:?}"),
            Row::SideEffect { what, is_open, .. } => format!("{what}, open: {is_open}"),
            Row::Entry { entry, fold } => format!("{entry} {fold:?}"),
            Row::MergeOrder => "merge order".to_string(),
        }
    }

    #[test]
    fn a_section_with_nothing_to_show_is_left_out() {
        let files = [changed("sync", &["a.ts", "b.ts"])];
        let main = || entry("sync", None, &["b.ts", "a.ts"]);
        let mut told = story(vec![main()], Vec::new());
        let lines = ["/w/sync/b.ts AlwaysOpen", "/w/sync/a.ts AlwaysOpen"];
        assert_eq!(shown(&files, &told), ["1 MainChange", lines[0], lines[1]]);
        told.why.push(Why {
            text: "Retry".to_string(),
            repo: None,
            from: WhyFrom::Prompt,
        });
        assert_eq!(
            shown(&files, &told),
            ["1 why", "2 MainChange", lines[0], lines[1]]
        );
    }

    #[test]
    fn hidden_characters_show_in_a_side_effect() {
        let files = [changed("sync", &["a.ts", "a.test.ts"])];
        let told = story(
            vec![entry("sync", None, &["a.ts"])],
            vec![entry("sync", Some("One\u{200b} new test"), &["a.test.ts"])],
        );
        assert_eq!(
            shown(&files, &told).last().unwrap(),
            "One<U+200B> new test, open: false"
        );
    }

    #[test]
    fn a_side_effect_shows_its_files_only_when_its_open() {
        let files = [changed("sync", &["a.ts", "a.test.ts", "mock.ts", "z.ts"])];
        let told = story(
            vec![entry("sync", None, &["a.ts"])],
            vec![
                entry("sync", Some("One new test"), &["a.test.ts", "mock.ts"]),
                entry("sync", None, &["z.ts"]),
            ],
        );
        assert_eq!(
            shown(&files, &told)[2..],
            [
                "2 SideEffects",
                "One new test, open: false",
                "/w/sync/z.ts Closed"
            ]
        );
        let opened = ["/w/sync/mock.ts", "/w/sync/z.ts"];
        assert_eq!(
            shown_with(&files, &told, &opened)[2..],
            [
                "2 SideEffects",
                "One new test, open: true",
                "/w/sync/a.test.ts AlwaysOpen",
                "/w/sync/mock.ts AlwaysOpen",
                "/w/sync/z.ts Open"
            ]
        );
    }

    #[test]
    fn every_changed_file_shows_once_whatever_the_story_says() {
        let files = [changed("sync", &["a.ts", "b.ts", "new.ts"])];
        let told = story(
            vec![entry("sync", None, &["a.ts", "not-changed.ts", "a.ts"])],
            vec![
                entry("sync", Some("Only a file twice"), &["a.ts"]),
                entry("sync", None, &["b.ts"]),
            ],
        );
        assert_eq!(
            shown(&files, &told),
            [
                "1 MainChange",
                "/w/sync/a.ts AlwaysOpen",
                "2 SideEffects",
                "/w/sync/b.ts Closed",
                "/w/sync/new.ts Closed"
            ]
        );
    }

    #[test]
    fn a_story_with_none_of_the_files_shows_them_a_to_z() {
        let files = [changed("sync", &["b.ts", "a.ts"])];
        let a_to_z = ["/w/sync/a.ts AlwaysOpen", "/w/sync/b.ts AlwaysOpen"];
        assert_eq!(shown(&files, &DiffStory::default()), a_to_z);
        let of_another = story(vec![entry("web", None, &["a.ts"])], Vec::new());
        assert_eq!(shown(&files, &of_another), a_to_z);
    }

    #[test]
    fn a_gone_worktree_keeps_the_place_of_its_repo_in_the_main_change() {
        let only_side_effects = story(Vec::new(), vec![entry("web", None, &["b.ts"])]);
        assert_eq!(
            shown(
                &[gone("api"), changed("web", &["b.ts"])],
                &only_side_effects
            ),
            [
                "1 MainChange",
                "/w/api AlwaysOpen",
                "2 SideEffects",
                "/w/web/b.ts Closed"
            ]
        );
        let main = |names: &[&str]| {
            let entries = names.iter().map(|name| entry(name, None, &["b.ts"]));
            story(entries.collect(), Vec::new())
        };
        let between = [
            changed("sync", &["b.ts"]),
            gone("web"),
            changed("api", &["b.ts"]),
        ];
        assert_eq!(
            shown(&between, &main(&["sync", "api"])),
            [
                "1 MainChange",
                "/w/sync/b.ts AlwaysOpen",
                "/w/web AlwaysOpen",
                "/w/api/b.ts AlwaysOpen"
            ]
        );
        let first = [gone("sync"), changed("web", &["b.ts"])];
        assert_eq!(
            shown(&first, &main(&["web"]))[1..],
            ["/w/sync AlwaysOpen", "/w/web/b.ts AlwaysOpen"]
        );
    }

    fn order_of(paths: &[&str], what: Option<&str>, opened: &[&str]) -> StoryOrder {
        let list = StoryList::a_to_z(&[changed("sync", &[&["main.ts"], paths].concat())]);
        let told = story(
            vec![entry("sync", None, &["main.ts"])],
            vec![entry("sync", what, paths)],
        );
        let opened = opened.iter().map(|file| file.to_string().into()).collect();
        let told = Told {
            story: &told,
            repos: &[],
            opened: &opened,
        };
        StoryOrder::of_story(&list, &told)
    }

    #[test]
    fn a_row_that_went_away_leads_to_the_row_with_its_file() {
        let what = Some("Two new tests");
        let closed = order_of(&["a.test.ts", "b.test.ts"], what, &[]);
        let open = order_of(&["a.test.ts", "b.test.ts"], what, &["/w/sync/a.test.ts"]);
        let fewer = order_of(&["b.test.ts"], what, &[]);
        let effect = "side-effect:/w/sync/a.test.ts";
        let like = |row: &str, before: &StoryOrder, now: &StoryOrder| {
            now.row_like(row, before).map(ToString::to_string)
        };
        let file = "row:/w/sync/b.test.ts";
        assert_eq!(like(file, &open, &closed).as_deref(), Some(effect));
        assert_eq!(
            like(effect, &open, &fewer).as_deref(),
            Some("side-effect:/w/sync/b.test.ts")
        );
        let heading = "heading:MainChange";
        assert_eq!(like(heading, &open, &fewer).as_deref(), Some(heading));
        assert_eq!(like("row:/w/sync/a.test.ts", &open, &fewer), None);
        assert!(!closed.shows_lines_of("/w/sync/a.test.ts"));
        assert!(open.shows_lines_of("/w/sync/b.test.ts"));
        assert!(closed.shows_lines_of("/w/sync/main.ts"));
    }
}
