use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use tako_protocol::learner::Area;
use tako_protocol::learning_session::Topic;
use tako_protocol::storage::RepoId;

use super::item::{Item, ItemState};
use super::shelf::{PRACTICE, Shelf};
use crate::learner::concepts::{Concepts, Key};
use crate::repos_with::repos_with;

pub fn items_about(home: &Path, area: &Area) -> u32 {
    let items = match area {
        Area::Code { repo, path } => {
            let path = path.trim_end_matches('/');
            let is_about = |item: &Item| {
                let lines = item.head.source.lines();
                lines.is_some_and(|own| Path::new(&own.path).starts_with(path))
            };
            active(home, Some(repo)).filter(is_about).count()
        }
        Area::Concept { name } => {
            let keys = Concepts::read_or_none(home).keys_of(name);
            let is_about = |item: &Item| {
                let mut concepts = item.head.concepts.iter();
                concepts.any(|own| keys.contains(&Key::of(own)))
            };
            let repos = repos_with(PRACTICE, home);
            let repos = repos.iter().map(Some).chain([None]);
            repos
                .flat_map(|repo| active(home, repo))
                .filter(is_about)
                .count()
        }
    };
    u32::try_from(items).unwrap_or(u32::MAX)
}

fn active(home: &Path, repo: Option<&RepoId>) -> impl Iterator<Item = Item> {
    let items = Shelf::of(home, repo).all().unwrap_or_default();
    let items = items.into_iter().filter_map(|own| own.item.ok());
    items.filter(Item::is_active)
}

pub struct AboutATopic<'a> {
    topic: &'a Topic,
    concepts: HashSet<Key>,
}

impl AboutATopic<'_> {
    pub fn of<'a>(topic: &'a Topic, known: &Concepts) -> AboutATopic<'a> {
        let names = topic.concepts.iter();
        AboutATopic {
            topic,
            concepts: names.flat_map(|name| known.keys_of(name)).collect(),
        }
    }

    pub fn has(&self, repo: Option<&RepoId>, item: &Item) -> bool {
        let file = item.head.source.lines().map(|own| &own.path);
        let is_its_file = repo == self.topic.repo.as_ref()
            && file.is_some_and(|file| self.topic.files.contains(file));
        let mut concepts = item.head.concepts.iter();
        is_its_file || concepts.any(|own| self.concepts.contains(&Key::of(own)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WaitsForASession {
    TooHard,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum About {
    File(String),
    Concept(String),
}

pub struct Waits {
    pub about: About,
    pub why: WaitsForASession,
    pub items: u32,
}

pub fn items_for_a_session(home: &Path, repo: Option<&RepoId>) -> Vec<Waits> {
    let items = Shelf::of(home, repo).all().unwrap_or_default();
    let items: Vec<Item> = items.into_iter().filter_map(|own| own.item.ok()).collect();
    let most_of = |state, why| {
        let mut count: BTreeMap<About, u32> = BTreeMap::new();
        let own = items.iter().filter(|item| item.head.state == Some(state));
        for about in own.flat_map(what_its_about) {
            *count.entry(about).or_default() += 1;
        }
        let mut waits: Vec<Waits> = count
            .into_iter()
            .map(|(about, items)| Waits { about, why, items })
            .collect();
        waits.sort_by_key(|own| Reverse(own.items));
        waits
    };
    let mut waits = most_of(ItemState::Later, WaitsForASession::TooHard);
    waits.extend(most_of(ItemState::Changed, WaitsForASession::Stale));
    waits
}

fn what_its_about(item: &Item) -> Vec<About> {
    let file = item.head.source.lines();
    let file = file.map(|own| About::File(own.path.clone()));
    let concepts = item.head.concepts.iter().cloned().map(About::Concept);
    file.into_iter().chain(concepts).collect()
}
