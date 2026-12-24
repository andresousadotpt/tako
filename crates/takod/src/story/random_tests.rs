use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use tako_protocol::storage::RepoId;
use tako_protocol::story::StoryEntry;
use tako_protocol::worktree::ChangedFile;

use super::samples::{change, changed, renamed};
use super::{Change, StoryFile, tell};

const ROUNDS: u64 = 3_000;
const REPOS: [&str; 3] = ["api", "web", "sync"];
const NAMES: [&str; 8] = [
    "src/client.rs",
    "src/index.rs",
    "src/a b.rs",
    "tests/client.rs",
    "Cargo.lock",
    "README.md",
    "src/é.rs",
    "src/api.pb.rs",
];
const BROKEN: [&str; 3] = ["main: [", "- src/index.rs", "main: {a: b}"];

struct Random {
    seed: u64,
    step: u64,
}

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.step += 1;
        let mut hasher = DefaultHasher::new();
        (self.seed, self.step).hash(&mut hasher);
        usize::try_from(hasher.finish() % limit as u64).unwrap()
    }

    fn one_in(&mut self, chances: usize) -> bool {
        self.below(chances) == 0
    }

    fn changed_files(&mut self) -> Vec<ChangedFile> {
        let mut files = Vec::new();
        for name in NAMES {
            match self.below(4) {
                0 => files.push(ChangedFile {
                    added: u32::try_from(self.below(50)).unwrap(),
                    ..changed(name)
                }),
                1 => files.push(renamed(NAMES[self.below(NAMES.len())], name)),
                _ => {}
            }
        }
        files
    }

    fn users(&mut self) -> BTreeMap<String, usize> {
        let mut users = BTreeMap::new();
        for name in NAMES {
            if self.one_in(4) {
                users.insert(name.to_string(), 1 + self.below(3));
            }
        }
        users
    }

    fn paths(&mut self) -> String {
        let count = self.below(5);
        let paths: Vec<String> = (0..count)
            .map(|_| match self.below(NAMES.len() + 1) {
                index if index < NAMES.len() => format!("'{}'", NAMES[index]),
                _ => "'../gone.rs'".to_string(),
            })
            .collect();
        paths.join(", ")
    }

    fn story_text(&mut self) -> String {
        if self.one_in(8) {
            return BROKEN[self.below(BROKEN.len())].to_string();
        }
        let mut text = "why: Retry\n".to_string();
        if !self.one_in(3) {
            text += &format!("main: [{}]\n", self.paths());
        }
        if !self.one_in(4) {
            let (alone, together) = (self.paths(), self.paths());
            text += &format!("side_effects: [{{what: Tests, paths: [{together}]}}, {alone}]\n");
        }
        text
    }

    fn change(&mut self, repo: &str) -> Change {
        let has_story_file = !self.one_in(4);
        let text = self.story_text();
        let story_file =
            StoryFile::parse(Path::new("story.yaml"), text.as_bytes(), &[] as &[&str]).ok();
        Change {
            files: self.changed_files(),
            users: self.users(),
            story_file: story_file.filter(|_| has_story_file),
            generated: std::iter::once("src/api.pb.rs".to_string()).collect(),
            ..change(repo, &[])
        }
    }
}

fn shown(entries: &[StoryEntry]) -> impl Iterator<Item = (PathBuf, String)> {
    entries.iter().flat_map(|entry| {
        let in_worktree = |path: &String| (entry.worktree.clone(), path.clone());
        entry.paths.iter().map(in_worktree)
    })
}

fn all_files(changes: &[Change]) -> Vec<(PathBuf, String)> {
    let mut files: Vec<(PathBuf, String)> = changes
        .iter()
        .flat_map(|change| {
            let in_worktree = |file: &ChangedFile| (change.worktree.clone(), file.path.clone());
            change.files.iter().map(in_worktree)
        })
        .collect();
    files.sort();
    files
}

#[test]
fn every_changed_file_shows_once_for_any_story_file() {
    for seed in 0..ROUNDS {
        let mut random = Random { seed, step: 0 };
        let changes = REPOS.map(|repo| random.change(repo));
        let order = [RepoId(REPOS[random.below(REPOS.len())].to_string())];
        let story = tell(&changes.each_ref(), &order, None);
        let mut files: Vec<_> = shown(&story.main)
            .chain(shown(&story.side_effects))
            .collect();
        files.sort();
        assert_eq!(files, all_files(&changes), "seed {seed}: {changes:?}");
        assert_eq!(story.main.is_empty(), files.is_empty(), "seed {seed}");
        let entries = story.main.iter().chain(&story.side_effects);
        assert!(
            entries.clone().all(|entry| !entry.paths.is_empty()),
            "seed {seed}"
        );
    }
}
