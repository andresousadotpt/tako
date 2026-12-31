use std::cmp::Reverse;

use tako_protocol::learner::{CountedLines, LearnerMapParams, LearnerMapResult, MapArea, MapSort};

use super::Learner;
use super::folders::{Area, Areas, Shares, as_a_folder};
use super::lines::Lines;
use crate::loops::read_prompt::is_high_stakes;

const MOST_BOXES: usize = 40;
const MOST_ROWS: usize = 100;

pub struct ReadyToDraw<'a> {
    pub lines: &'a Lines,
    pub counted: CountedLines,
    pub high_stakes: &'a [String],
}

impl Learner {
    pub fn map(&self, params: &LearnerMapParams, ready: ReadyToDraw) -> LearnerMapResult {
        let areas = {
            let mut logs = self.logs();
            let log = logs.of_repo(&params.repo);
            Areas::of(log, ready.lines, |path| {
                is_high_stakes(path, ready.high_stakes)
            })
        };
        let folder = as_a_folder(&params.folder);
        let shares = Shares::of(&areas);
        let mut boxes: Vec<(&str, &Area)> = areas.children(&folder).collect();
        boxes.sort_by_key(|(path, area)| (Reverse(area.lines), *path));
        let smaller = boxes.split_off(boxes.len().min(MOST_BOXES));
        let smaller_lines: u64 = smaller.iter().map(|(_, area)| area.lines).sum();
        LearnerMapResult {
            counted: ready.counted,
            known_percent: shares.known_percent(),
            unread_percent: shares.unread_percent(),
            cant_save: self.cant_save(),
            boxes: shown(&boxes),
            smaller_boxes: super::count(smaller.iter()),
            smaller_lines: u32::try_from(smaller_lines).unwrap_or(u32::MAX),
            rows: rows(&areas, &folder, params),
            files_and_folders: super::count(areas.below(&folder)),
        }
    }
}

fn shown(areas: &[(&str, &Area)]) -> Vec<MapArea> {
    areas.iter().map(|(path, area)| area.shown(path)).collect()
}

fn rows(areas: &Areas, folder: &str, params: &LearnerMapParams) -> Vec<MapArea> {
    let wanted = params.filter.trim().to_lowercase();
    let mut rows = Vec::new();
    if wanted.is_empty() {
        areas.one_row_per_level(folder, &mut rows);
    } else {
        let has_it = |path: &str| path[folder.len()..].to_lowercase().contains(&wanted);
        rows.extend(areas.below(folder).filter(|(path, _)| has_it(path)));
    }
    let newest = |area: &Area| area.newest.as_ref().map(|newest| newest.at);
    match params.sort {
        MapSort::KnownLeast => {
            rows.sort_by_key(|(path, area)| (area.level(), Reverse(area.lines), *path));
        }
        MapSort::KnownBest => {
            rows.sort_by_key(|(path, area)| (Reverse(area.level()), Reverse(area.lines), *path));
        }
        MapSort::NewestChange => {
            rows.sort_by_key(|(path, area)| (Reverse(newest(area)), *path));
        }
        MapSort::Path => rows.sort_by_key(|(path, _)| *path),
    }
    rows.truncate(MOST_ROWS);
    shown(&rows)
}

#[cfg(test)]
mod tests {
    use tako_protocol::storage::RepoId;
    use time::macros::datetime;
    use time::{Duration, OffsetDateTime};

    use super::*;
    use crate::learner::events::{Outcome, ShippedBy, What};
    use crate::learner::test_events::{Story, sure};

    const START: OffsetDateTime = datetime!(2026-01-05 09:00 UTC);

    struct Setup {
        _home: tempfile::TempDir,
        learner: Learner,
        lines: Lines,
    }

    fn repo() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    fn known(file: &str, times: usize) -> Story {
        (0..times).fold(Story::starts(START).in_files(&[file]), |story, _| {
            story.next_task().then(sure(Outcome::Right))
        })
    }

    fn shipped(files: &[&str]) -> Story {
        let shipped = What::Shipped {
            lines: 9,
            by: ShippedBy::PullRequest,
            learning_off: false,
            arm: Some("Writer".to_string()),
        };
        Story::starts(START + Duration::days(2))
            .in_files(files)
            .then(shipped)
    }

    impl Setup {
        fn with(files: &[(&str, u32)], stories: &[Story]) -> Setup {
            let home = tempfile::tempdir().unwrap();
            let learner = Learner::new(home.path());
            for happened in stories.iter().flat_map(|story| &story.events) {
                let event = happened.event.clone();
                learner.append(Some(&repo()), event).unwrap();
            }
            Setup {
                _home: home,
                learner,
                lines: Lines::with_counts(files),
            }
        }

        fn map(&self, folder: &str, filter: &str, sort: MapSort) -> LearnerMapResult {
            let params = LearnerMapParams {
                repo: repo(),
                folder: folder.to_string(),
                filter: filter.to_string(),
                sort,
            };
            let ready = ReadyToDraw {
                lines: &self.lines,
                counted: CountedLines::Counted,
                high_stakes: &["src/billing".to_string()],
            };
            self.learner.map(&params, ready)
        }
    }

    fn paths(areas: &[MapArea]) -> Vec<&str> {
        areas.iter().map(|area| area.path.as_str()).collect()
    }

    fn api() -> Setup {
        let files = [
            ("README.md", 10),
            ("src/auth/oauth.ts", 60),
            ("src/auth/session.ts", 40),
            ("src/billing/tax.ts", 100),
            ("src/db/a.ts", 100),
            ("src/db/b.ts", 50),
            ("src/sync/client.ts", 200),
            ("src/sync/queue.ts", 100),
        ];
        let stories = [
            known("src/db/a.ts", 5),
            known("src/db/b.ts", 5),
            known("src/sync/client.ts", 4),
            known("src/sync/queue.ts", 1),
            shipped(&["src/auth/oauth.ts", "src/auth/session.ts"]),
        ];
        Setup::with(&files, &stories)
    }

    #[test]
    fn a_folder_is_the_average_of_its_files_by_lines() {
        let map = api().map("src", "", MapSort::KnownLeast);
        let found: Vec<_> = map
            .boxes
            .iter()
            .map(|own| (own.path.as_str(), own.files, own.lines, own.level))
            .collect();
        assert_eq!(
            found,
            [
                ("src/sync/", 2, 300, 3),
                ("src/db/", 2, 150, 5),
                ("src/auth/", 2, 100, 0),
                ("src/billing/", 1, 100, 0),
            ]
        );
        assert_eq!((map.known_percent, map.unread_percent), (53, 15));
        let top = api().map("", "", MapSort::KnownLeast);
        assert_eq!(paths(&top.boxes), ["src/", "README.md"]);
    }

    #[test]
    fn a_folder_with_one_level_is_one_row() {
        let map = api().map("src/", "", MapSort::KnownLeast);
        let rows = [
            "src/auth/",
            "src/billing/",
            "src/sync/queue.ts",
            "src/sync/client.ts",
            "src/db/",
        ];
        assert_eq!(paths(&map.rows), rows);
        assert_eq!(map.files_and_folders, 11);
        let best = api().map("src/", "", MapSort::KnownBest);
        assert_eq!(paths(&best.rows)[..2], ["src/db/", "src/sync/client.ts"]);
        let newest = api().map("src/", "", MapSort::NewestChange);
        assert_eq!(paths(&newest.rows)[0], "src/auth/");
    }

    #[test]
    fn a_filter_finds_files_and_folders_by_name() {
        let map = api().map("src/", "SESS", MapSort::Path);
        assert_eq!(paths(&map.rows), ["src/auth/session.ts"]);
        let folders = api().map("src/", "sync", MapSort::Path);
        assert_eq!(paths(&folders.rows)[0], "src/sync/");
        assert!(api().map("src/", "src", MapSort::Path).rows.is_empty());
    }

    #[test]
    fn code_you_never_saw_says_which_arm_wrote_it() {
        let map = api().map("src/", "", MapSort::KnownLeast);
        let auth = &map.rows[0];
        assert_eq!((auth.black_boxes, auth.you_opened_one), (2, false));
        assert!(auth.is_high_stakes);
        let change = auth.last_change.as_ref().unwrap();
        assert_eq!(change.by_arm.as_deref(), Some("Writer"));
        assert!(map.rows[1].is_high_stakes);
        assert!(!map.rows[4].is_high_stakes);
    }

    #[test]
    fn code_you_wrote_most_of_says_so() {
        let wrote = |file: &str, lines| {
            let story = Story::starts(START).in_files(&[file]);
            story.then(What::Wrote { lines })
        };
        let files = [("a.ts", 20), ("b.ts", 20)];
        let setup = Setup::with(&files, &[wrote("a.ts", 11), wrote("b.ts", 10)]);
        let map = setup.map("", "", MapSort::Path);
        let most: Vec<_> = map.boxes.iter().map(|own| own.you_wrote_most).collect();
        assert_eq!(most, [true, false]);
        assert!(map.boxes[0].last_change.as_ref().unwrap().by_you);
    }

    #[test]
    fn the_smallest_boxes_become_one() {
        let names: Vec<String> = (0..52).map(|own| format!("{own:02}.ts")).collect();
        let files: Vec<(&str, u32)> = names.iter().map(|name| (name.as_str(), 3)).collect();
        let map = Setup::with(&files, &[]).map("", "", MapSort::Path);
        assert_eq!(map.boxes.len(), 40);
        assert_eq!((map.smaller_boxes, map.smaller_lines), (12, 36));
        assert_eq!((map.known_percent, map.unread_percent), (0, 0));
    }

    #[test]
    fn an_empty_repo_has_no_boxes() {
        let map = Setup::with(&[], &[]).map("", "", MapSort::Path);
        assert!(map.boxes.is_empty() && map.rows.is_empty());
        assert_eq!(map.known_percent, 0);
    }
}
