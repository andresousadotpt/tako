use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};

use tako_protocol::learner::{Ability, AbilityShare, Share};
use tako_protocol::learning_session::Topic;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use time::{Duration, OffsetDateTime};

use super::concepts::{Concepts, Key};
use super::debt::{SessionsMadeAt, still_there};
use super::events::{Happened, OneTask, What};
use super::{KNOWN_FROM, Learner, Standing, about, results};

const JUST_NOW: Duration = Duration::days(7);

pub struct ShippedTask {
    pub at: OffsetDateTime,
    pub files: Vec<String>,
    pub session: Option<SessionId>,
}

pub struct WeakArea {
    pub place: Place,
    pub ability: Ability,
    pub right: Share,
}

pub enum Place {
    File(String),
    Concept(String),
}

impl Learner {
    pub fn just_shipped(
        &self,
        repo: &RepoId,
        sessions: &SessionsMadeAt,
        now: OffsetDateTime,
        most: usize,
    ) -> Vec<ShippedTask> {
        let mut logs = self.logs();
        let log = logs.of_repo(repo);
        let mut seen: HashSet<OneTask> = HashSet::new();
        let newest_first = log.everything().into_iter().rev();
        newest_first
            .filter(|happened| happened.at >= now - JUST_NOW)
            .filter(|happened| matches!(happened.event.what, What::Shipped { .. }))
            .filter(|happened| {
                happened
                    .event
                    .of_task()
                    .is_none_or(|task| seen.insert(task))
            })
            .take(most)
            .map(|happened| {
                let session = happened.event.of_session();
                ShippedTask {
                    at: happened.at,
                    files: log.files_now(happened),
                    session: session.and_then(|session| still_there(session, sessions)),
                }
            })
            .collect()
    }

    pub fn weakest_files(&self, repo: &RepoId) -> Vec<WeakArea> {
        let mut logs = self.logs();
        let log = logs.of_repo(repo);
        let files = log.files_in("").into_iter();
        let weak = files.filter_map(|file| {
            let place = Place::File(file.to_string());
            weak_area(place, &log.of_file(file))
        });
        weakest_first(weak)
    }

    pub fn weakest_ability(&self, topic: &Topic) -> Option<Ability> {
        let known = Concepts::read_or_none(&self.home);
        let mut logs = self.logs();
        let events = match &topic.repo {
            Some(repo) if !topic.files.is_empty() => {
                let files: Vec<&str> = topic.files.iter().map(String::as_str).collect();
                logs.of_repo(repo).of_files(&files)
            }
            _ => {
                let concepts = topic.concepts.iter();
                let keys = concepts.flat_map(|name| known.keys_of(name)).collect();
                about(&logs, &keys)
            }
        };
        weakest_of(&events).map(|own| own.ability)
    }

    pub fn known_name_of(&self, concept: &str) -> String {
        let known = Concepts::read_or_none(&self.home);
        let own = known.find(concept);
        own.map_or_else(|| concept.to_string(), |own| own.name.clone())
    }

    pub fn weakest_concepts_with_no_repo(&self) -> Vec<WeakArea> {
        let known = Concepts::read_or_none(&self.home);
        let logs = self.logs();
        let named = logs.no_repo.everything().into_iter();
        let named = named.flat_map(|happened| &happened.event.concepts);
        let by_key: BTreeMap<String, &String> = named
            .map(|name| (Key::of(name).as_str().to_string(), name))
            .collect();
        let weak = by_key.into_values().filter_map(|name| {
            let events = about(&logs, &known.keys_of(name));
            weak_area(Place::Concept(name.clone()), &events)
        });
        weakest_first(weak)
    }
}

fn weak_area(place: Place, events: &[&Happened]) -> Option<WeakArea> {
    if Standing::of(events).level >= KNOWN_FROM {
        return None;
    }
    let AbilityShare { ability, right } = weakest_of(events)?;
    Some(WeakArea {
        place,
        ability,
        right,
    })
}

fn weakest_of(events: &[&Happened]) -> Option<AbilityShare> {
    let abilities = results::abilities(events).into_iter();
    let weak = abilities.filter(|own| results::says_enough(own) && own.right.percent < Some(100));
    weak.min_by_key(|own| own.right.percent)
}

fn weakest_first(areas: impl Iterator<Item = WeakArea>) -> Vec<WeakArea> {
    let mut areas: Vec<WeakArea> = areas.collect();
    areas.sort_by_key(|own| (own.right.percent, Reverse(own.right.answers)));
    areas
}
