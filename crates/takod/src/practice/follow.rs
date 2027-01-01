use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use super::item::{Item, ItemState};
use super::shelf::{OnTheShelf, Shelf, name_of};
use super::source_lines::{Lines, SourceLines};
use crate::git::base_branch::is_ancestor;
use crate::git::objects::{self, TextLimits};
use crate::git::{Git, GitError, changes, commit};

const LIMITS: TextLimits = TextLimits {
    file: 1_000_000,
    total: 50_000_000,
};

struct Repo<'a> {
    git: &'a Git,
    folder: &'a Path,
    head: String,
    in_history: BTreeMap<String, bool>,
}

struct NewPlace {
    path: String,
    lines: Lines,
}

pub fn follow_the_code(git: &Git, folder: &Path, shelf: &Shelf) -> io::Result<()> {
    let items: Vec<OnTheShelf> = shelf.all()?.into_iter().filter(follows_code).collect();
    if items.is_empty() {
        return Ok(());
    }
    let Ok(head) = commit::head(git, folder) else {
        return Ok(());
    };
    let mut repo = Repo {
        git,
        folder,
        head,
        in_history: BTreeMap::new(),
    };
    let sources = items
        .iter()
        .filter_map(|own| lines_of(own.item.as_ref().ok()?));
    let mut paths: Vec<&str> = sources.map(|source| source.path.as_str()).collect();
    paths.sort_unstable();
    paths.dedup();
    let texts = repo.texts(&paths).map_err(io::Error::other)?;
    for OnTheShelf { path, item } in items {
        let Ok(item) = item else { continue };
        let followed = repo.follow(item.clone(), &texts);
        let followed = followed.map_err(io::Error::other)?;
        if followed != item {
            shelf
                .proven_tests()
                .follow(&name_of(&path), &item, &followed)?;
            shelf.replace(&path, &followed)?;
        }
    }
    Ok(())
}

fn follows_code(own: &OnTheShelf) -> bool {
    let item = own.item.as_ref().ok();
    let can_move = |source: &SourceLines| !source.before_the_fix;
    item.is_some_and(|item| !is_gone(item) && lines_of(item).is_some_and(can_move))
}

fn is_gone(item: &Item) -> bool {
    matches!(item.head.state, Some(ItemState::Flagged | ItemState::Over))
}

fn lines_of(item: &Item) -> Option<&SourceLines> {
    item.head.source.lines()
}

impl Repo<'_> {
    fn texts(&self, paths: &[&str]) -> Result<BTreeMap<String, Vec<u8>>, GitError> {
        objects::texts(self.git, self.folder, &self.head, paths, LIMITS)
    }

    fn follow(
        &mut self,
        mut item: Item,
        texts: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Item, GitError> {
        let Some(source) = item.head.source.lines_mut() else {
            return Ok(item);
        };
        let old_commit = match source.commit.clone() {
            Some(commit) if self.has_in_history(&commit) => Some(commit),
            _ => None,
        };
        let mut found = place_in(source, &source.path, texts);
        if let (None, Some(commit)) = (&found, &old_commit) {
            found = self.after_a_move(source, commit)?;
        }
        match found {
            Some(NewPlace { path, lines }) => {
                let is_there = source.path == path && source.lines == lines;
                if !is_there || old_commit.is_none() {
                    source.path = path;
                    source.lines = lines;
                    source.commit = Some(self.head.clone());
                }
                item.head.state = item.head.state.filter(|state| *state != ItemState::Changed);
            }
            None if old_commit.is_some() => {
                item.head.state = item.head.state.or(Some(ItemState::Changed));
            }
            None => {}
        }
        Ok(item)
    }

    fn has_in_history(&mut self, commit: &str) -> bool {
        if let Some(known) = self.in_history.get(commit) {
            return *known;
        }
        let is_in = is_ancestor(self.git, self.folder, commit, &self.head).unwrap_or(false);
        self.in_history.insert(commit.to_string(), is_in);
        is_in
    }

    fn after_a_move(
        &self,
        source: &SourceLines,
        commit: &str,
    ) -> Result<Option<NewPlace>, GitError> {
        let changes = changes::between(self.git, self.folder, commit, &self.head)?;
        let moved = changes
            .into_iter()
            .find(|change| change.old_path.as_deref() == Some(&source.path));
        let Some(moved) = moved else {
            return Ok(None);
        };
        let texts = self.texts(&[&moved.path])?;
        Ok(place_in(source, &moved.path, &texts))
    }
}

fn place_in(
    source: &SourceLines,
    path: &str,
    texts: &BTreeMap<String, Vec<u8>>,
) -> Option<NewPlace> {
    let text = String::from_utf8_lossy(texts.get(path)?);
    let lines = source.find_in(&text)?;
    Some(NewPlace {
        path: path.to_string(),
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::super::item::{Source, samples::why_a_key};
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    const CLIENT: &str = "client.ts";
    const SENDS: &str = "send(key)\nsave(key)";

    struct Followed {
        home: tempfile::TempDir,
        repo: TestRepo,
    }

    impl Followed {
        fn new() -> Followed {
            let own = Followed {
                home: tempfile::tempdir().unwrap(),
                repo: TestRepo::with_a_commit(),
            };
            let lines = SourceLines::new(CLIENT, "1-2".parse().unwrap(), SENDS);
            own.shelf().put(&why_a_key(Source::Code(lines))).unwrap();
            own
        }

        fn shelf(&self) -> Shelf {
            Shelf::of(self.home.path(), None)
        }

        fn follow(&self) -> Item {
            follow_the_code(&test_repo::git(), self.repo.path(), &self.shelf()).unwrap();
            self.shelf().all().unwrap().remove(0).item.unwrap()
        }

        fn after(&self, path: &str, text: &str) -> Item {
            self.repo.write(path, text);
            self.repo.commit("Change");
            self.follow()
        }

        fn head(&self) -> String {
            self.repo.git(&["rev-parse", "HEAD"])
        }
    }

    fn place(item: &Item) -> (String, String) {
        let source = lines_of(item).unwrap();
        (source.path.clone(), source.lines.to_string())
    }

    fn commit_of(item: &Item) -> Option<String> {
        lines_of(item).unwrap().commit.clone()
    }

    #[test]
    fn an_item_gets_its_commit_once_you_have_its_lines() {
        let own = Followed::new();
        let waits = own.follow();
        assert_eq!((commit_of(&waits), waits.head.state), (None, None));
        let has_it = own.after(CLIENT, SENDS);
        assert_eq!(commit_of(&has_it), Some(own.head()));
        let commit = own.head();
        assert_eq!(commit_of(&own.after("other.ts", "a()")), Some(commit));
    }

    #[test]
    fn lines_that_moved_are_found_in_the_file_and_in_a_renamed_one() {
        let own = Followed::new();
        own.after(CLIENT, SENDS);
        let lower = own.after(CLIENT, &format!("log()\n\n{SENDS}\n"));
        assert_eq!(place(&lower), (CLIENT.to_string(), "3-4".to_string()));
        assert_eq!(commit_of(&lower), Some(own.head()));
        own.repo.git(&["mv", CLIENT, "api.ts"]);
        own.repo.commit("Rename");
        let renamed = own.follow();
        assert_eq!(place(&renamed), ("api.ts".to_string(), "3-4".to_string()));
        assert_eq!(renamed.head.state, None);
    }

    #[test]
    fn an_item_whose_lines_changed_says_so_until_they_are_back() {
        let own = Followed::new();
        own.after(CLIENT, SENDS);
        let commit = own.head();
        let changed = own.after(CLIENT, "send(key)\nsaveOnce(key)");
        assert_eq!(changed.head.state, Some(ItemState::Changed));
        assert_eq!(commit_of(&changed), Some(commit));
        assert_eq!(own.after(CLIENT, SENDS).head.state, None);
        own.repo.git(&["rm", "-q", CLIENT]);
        own.repo.commit("Remove");
        assert_eq!(own.follow().head.state, Some(ItemState::Changed));
    }

    #[test]
    fn a_branch_without_the_code_changes_no_item() {
        let own = Followed::new();
        own.repo.git(&["branch", "old"]);
        own.after(CLIENT, SENDS);
        own.repo.git(&["switch", "-q", "old"]);
        assert_eq!(own.follow().head.state, None);
    }
}
