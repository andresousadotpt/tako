mod check;
pub mod file;
pub mod names;
mod no_file;
#[cfg(test)]
mod random_tests;
#[cfg(test)]
pub(crate) mod samples;
pub mod shown_last;
pub mod why;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tako_protocol::storage::RepoId;
use tako_protocol::story::{DiffStory, StoryEntry};
use tako_protocol::worktree::ChangedFile;

pub use self::file::StoryFile;
pub use self::why::{from_prompt, plain_text};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub repo: RepoId,
    pub worktree: PathBuf,
    pub files: Vec<ChangedFile>,
    pub generated: BTreeSet<String>,
    pub users: BTreeMap<String, usize>,
    pub story_file: Option<StoryFile>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Order {
    main: Vec<String>,
    side_effects: Vec<Group>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Group {
    what: Option<String>,
    paths: Vec<String>,
}

impl Group {
    fn of_one(path: &str) -> Group {
        Group {
            what: None,
            paths: vec![path.to_string()],
        }
    }
}

pub fn tell(changes: &[&Change], repo_order: &[RepoId], prompt: Option<&str>) -> DiffStory {
    let changes = in_repo_order(changes, repo_order);
    let mut story = DiffStory {
        why: why::of_all(&changes, prompt),
        ..DiffStory::default()
    };
    for (change, order) in changes.iter().zip(orders(&changes)) {
        if !order.main.is_empty() {
            let main = Group {
                what: None,
                paths: order.main,
            };
            story.main.push(entry(change, main));
        }
        let side_effects = order.side_effects.into_iter();
        story
            .side_effects
            .extend(side_effects.map(|group| entry(change, group)));
    }
    story
}

fn in_repo_order<'a>(changes: &[&'a Change], repo_order: &[RepoId]) -> Vec<&'a Change> {
    let place = |change: &&Change| {
        repo_order
            .iter()
            .position(|repo| *repo == change.repo)
            .unwrap_or(repo_order.len())
    };
    let mut changes: Vec<&Change> = changes
        .iter()
        .copied()
        .filter(|change| !change.files.is_empty())
        .collect();
    changes.sort_by_key(place);
    changes
}

fn orders(changes: &[&Change]) -> Vec<Order> {
    let orders: Vec<Order> = changes.iter().map(|change| order_of(change)).collect();
    if orders.iter().any(|order| !order.main.is_empty()) {
        return orders;
    }
    changes
        .iter()
        .map(|change| no_file::order(change))
        .collect()
}

fn order_of(change: &Change) -> Order {
    change
        .story_file
        .as_ref()
        .and_then(|file| check::order(file, &change.files))
        .unwrap_or_else(|| no_file::order(change))
}

fn entry(change: &Change, group: Group) -> StoryEntry {
    StoryEntry {
        repo: change.repo.clone(),
        worktree: change.worktree.clone(),
        what: group.what,
        paths: group.paths,
    }
}

#[cfg(test)]
mod tests {
    use super::samples::{change, story_file};
    use super::*;

    fn with_file(repo: &str, files: &[&str], yaml: &str) -> Change {
        Change {
            story_file: Some(story_file(yaml)),
            ..change(repo, files)
        }
    }

    fn told(changes: &[Change], repo_order: &[RepoId], prompt: Option<&str>) -> DiffStory {
        tell(&changes.iter().collect::<Vec<_>>(), repo_order, prompt)
    }

    fn shown(entries: &[StoryEntry]) -> Vec<String> {
        entries
            .iter()
            .map(|entry| format!("{}: {}", entry.repo.0, entry.paths.join(" ")))
            .collect()
    }

    fn repos(names: &[&str]) -> Vec<RepoId> {
        names.iter().map(|name| RepoId(name.to_string())).collect()
    }

    #[test]
    fn all_main_changes_come_before_all_side_effects() {
        let changes = [
            with_file("api", &["a.rs", "b.rs"], "main: [b.rs]"),
            with_file("web", &["c.ts", "d.ts"], "main: [c.ts]"),
        ];
        let story = told(&changes, &[], None);
        assert_eq!(shown(&story.main), ["api: b.rs", "web: c.ts"]);
        assert_eq!(shown(&story.side_effects), ["api: a.rs", "web: d.ts"]);
        assert_eq!(story.main[0].worktree, changes[0].worktree);
    }

    #[test]
    fn repos_go_in_the_plans_order_and_then_the_sessions() {
        let changes = ["docs", "api", "web", "sync"].map(|repo| change(repo, &["a.rs"]));
        let story = told(&changes, &repos(&["sync", "gone", "api"]), None);
        assert_eq!(
            shown(&story.main),
            ["sync: a.rs", "api: a.rs", "docs: a.rs", "web: a.rs"]
        );
    }

    #[test]
    fn a_repo_can_have_only_side_effects_when_its_file_says_so() {
        let changes = [
            with_file("sync", &["client.ts"], "main: [client.ts]"),
            with_file("api", &["a.rs", "b.rs"], "side_effects: [b.rs]"),
        ];
        let story = told(&changes, &[], None);
        assert_eq!(shown(&story.main), ["sync: client.ts"]);
        assert_eq!(shown(&story.side_effects), ["api: b.rs", "api: a.rs"]);
    }

    #[test]
    fn a_repo_with_no_file_gives_the_main_change_too() {
        let changes = [
            change("sync", &["client.ts"]),
            with_file("api", &["a.rs"], "side_effects: [a.rs]"),
        ];
        let story = told(&changes, &[], None);
        assert_eq!(shown(&story.main), ["sync: client.ts"]);
        assert_eq!(shown(&story.side_effects), ["api: a.rs"]);
    }

    #[test]
    fn with_no_main_change_in_any_repo_tako_orders_them_all() {
        let changes = [
            with_file("api", &["a.rs"], "side_effects: [a.rs]"),
            with_file("web", &["b.ts"], "side_effects: [b.ts]"),
        ];
        let story = told(&changes, &[], None);
        assert_eq!(shown(&story.main), ["api: a.rs", "web: b.ts"]);
        assert!(story.side_effects.is_empty());
    }

    #[test]
    fn a_main_change_that_isnt_in_the_repo_doesnt_say_only_side_effects() {
        let changes = [
            with_file("sync", &["client.ts"], "main: [client.ts]"),
            with_file("api", &["a.rs"], "main: [gone.rs]\nside_effects: [a.rs]"),
        ];
        let story = told(&changes, &[], None);
        assert_eq!(shown(&story.main), ["sync: client.ts", "api: a.rs"]);
    }

    #[test]
    fn a_repo_with_no_change_isnt_in_the_story() {
        let changes = [
            with_file("api", &[], "why: Nothing yet\nmain: [a.rs]"),
            change("web", &["b.ts"]),
        ];
        let story = told(&changes, &[], None);
        assert_eq!(shown(&story.main), ["web: b.ts"]);
        assert!(story.why.is_empty());
        assert_eq!(told(&[], &[], Some("Retry")), DiffStory::default());
    }
}
