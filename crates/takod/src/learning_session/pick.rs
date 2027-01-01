use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use tako_protocol::learning_session::{Suggestion, Topic, WhySuggested};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use time::OffsetDateTime;

use crate::git::{Git, objects};
use crate::learner::debt::SessionsMadeAt;
use crate::learner::tags::is_in;
use crate::learner::{Learner, to_learn};
use crate::notes::{id, row};
use crate::practice::{About, Waits, WaitsForASession, items_for_a_session};
use crate::timestamp;

const MOST_ROWS: usize = 5;
const MOST_FILES: usize = 10;
const MOST_CONCEPTS: usize = 3;
const MOST_TRIED: usize = 50;
const HEAD: &str = "HEAD";

pub struct Place {
    pub repo: RepoId,
    pub folder: PathBuf,
    pub is_plain: bool,
}

pub struct Pick<'a> {
    pub home: &'a Path,
    pub learner: &'a Learner,
    pub git: &'a Git,
    pub places: &'a [Place],
    pub inside: Option<&'a str>,
    pub sessions: &'a SessionsMadeAt,
    pub titles: &'a BTreeMap<SessionId, String>,
    pub now: OffsetDateTime,
}

#[derive(Debug)]
struct Candidate {
    repo: Option<RepoId>,
    files: Vec<String>,
    concepts: Vec<String>,
    title: Option<String>,
    why: WhySuggested,
}

type FilesThere = BTreeMap<RepoId, BTreeSet<String>>;

impl Pick<'_> {
    pub fn rows(&self) -> Vec<Suggestion> {
        let sources = [
            self.still_unclear(),
            self.just_shipped(),
            self.skipped(),
            self.black_boxes(),
            self.items(),
            self.weakest(),
        ];
        let there = self.files_there(sources.iter().flatten());
        let firsts = sources.into_iter().filter_map(|candidates| {
            let mut candidates = candidates.into_iter();
            candidates.find_map(|own| self.suggestion(own, &there))
        });
        let mut rows: Vec<Suggestion> = Vec::new();
        for row in firsts {
            if !rows.iter().any(|own| is_the_same(&own.topic, &row.topic)) {
                rows.push(row);
            }
        }
        rows.truncate(MOST_ROWS);
        rows
    }

    fn repos(&self) -> impl Iterator<Item = Option<&RepoId>> {
        let none = self.places.is_empty().then_some(None);
        self.places
            .iter()
            .map(|place| Some(&place.repo))
            .chain(none)
    }

    fn still_unclear(&self) -> Vec<Candidate> {
        let lines = self.learner.still_unclear().into_iter();
        let here = lines.filter(|line| self.repos().any(|repo| repo == line.repo.as_ref()));
        let mut found: Vec<Candidate> = here
            .filter_map(|line| {
                let note = row::of(self.home, &id::path_in_home(&line.note)?).ok()?;
                Some(Candidate {
                    repo: line.repo,
                    files: line.files,
                    concepts: line.concepts,
                    title: Some(note.title),
                    why: WhySuggested::StillUnclear {
                        note: line.note,
                        at: line.at,
                    },
                })
            })
            .collect();
        found.sort_by_key(|own| Reverse(when(&own.why)));
        found
    }

    fn just_shipped(&self) -> Vec<Candidate> {
        let mut shipped: Vec<(&RepoId, to_learn::ShippedTask)> = self
            .places
            .iter()
            .flat_map(|place| {
                let tasks =
                    self.learner
                        .just_shipped(&place.repo, self.sessions, self.now, MOST_TRIED);
                tasks.into_iter().map(|task| (&place.repo, task))
            })
            .collect();
        shipped.sort_by_key(|(_, task)| Reverse(task.at));
        let shipped = shipped.into_iter().take(MOST_TRIED);
        shipped
            .map(|(repo, task)| Candidate {
                repo: Some(repo.clone()),
                files: task.files,
                concepts: Vec::new(),
                title: task
                    .session
                    .and_then(|session| self.titles.get(&session).cloned()),
                why: WhySuggested::JustShipped {
                    at: timestamp::of(task.at),
                },
            })
            .collect()
    }

    fn skipped(&self) -> Vec<Candidate> {
        let mut found = Vec::new();
        for skip in self.learner.open_skips() {
            let here = skip
                .parts
                .iter()
                .filter(|part| self.repos().any(|repo| repo == part.repo.as_ref()));
            found.extend(here.map(|part| Candidate {
                repo: part.repo.clone(),
                files: part.files.clone(),
                concepts: part.concepts.clone(),
                title: None,
                why: WhySuggested::Skipped {
                    debt: skip.debt.clone(),
                    question: skip.question,
                    at: timestamp::of(skip.at),
                },
            }));
        }
        found.truncate(MOST_TRIED);
        found
    }

    fn black_boxes(&self) -> Vec<Candidate> {
        let mut boxes = self.learner.debt(self.sessions).black_boxes;
        boxes.retain(|own| self.places.iter().any(|place| place.repo == own.repo));
        boxes.sort_by_key(|own| Reverse(own.times));
        let boxes = boxes.into_iter().take(MOST_TRIED);
        boxes
            .map(|own| Candidate {
                repo: Some(own.repo),
                files: vec![own.path],
                concepts: Vec::new(),
                title: None,
                why: WhySuggested::BlackBox { times: own.times },
            })
            .collect()
    }

    fn items(&self) -> Vec<Candidate> {
        let mut waits: Vec<(Option<&RepoId>, Waits)> = self
            .repos()
            .flat_map(|repo| {
                let own = items_for_a_session(self.home, repo).into_iter();
                own.map(move |waits| (repo, waits))
            })
            .collect();
        waits.sort_by_key(|(_, own)| (own.why, Reverse(own.items)));
        let waits = waits.into_iter().take(MOST_TRIED);
        waits
            .map(|(repo, own)| {
                let (files, concepts) = match own.about {
                    About::File(path) => (vec![path], Vec::new()),
                    About::Concept(name) => (Vec::new(), vec![name]),
                };
                let items = own.items;
                Candidate {
                    repo: repo.cloned(),
                    files,
                    concepts,
                    title: None,
                    why: match own.why {
                        WaitsForASession::TooHard => WhySuggested::TooHard { items },
                        WaitsForASession::Stale => WhySuggested::Stale { items },
                    },
                }
            })
            .collect()
    }

    fn weakest(&self) -> Vec<Candidate> {
        let mut weak: Vec<(Option<&RepoId>, to_learn::WeakArea)> = self
            .repos()
            .flat_map(|repo| {
                let own = match repo {
                    Some(repo) => self.learner.weakest_files(repo),
                    None => self.learner.weakest_concepts_with_no_repo(),
                };
                own.into_iter().map(move |own| (repo, own))
            })
            .collect();
        weak.sort_by_key(|(_, own)| own.right.percent);
        let weak = weak.into_iter().take(MOST_TRIED);
        weak.map(|(repo, own)| {
            let (files, concepts) = match own.place {
                to_learn::Place::File(path) => (vec![path], Vec::new()),
                to_learn::Place::Concept(name) => (Vec::new(), vec![name]),
            };
            Candidate {
                repo: repo.cloned(),
                files,
                concepts,
                title: None,
                why: WhySuggested::WeakestAbility {
                    ability: own.ability,
                    right: own.right,
                },
            }
        })
        .collect()
    }

    fn files_there<'a>(&self, candidates: impl Iterator<Item = &'a Candidate>) -> FilesThere {
        let mut wanted: BTreeMap<&RepoId, BTreeSet<String>> = BTreeMap::new();
        for own in candidates {
            if let Some(repo) = &own.repo {
                let files = own.files.iter().filter(|file| self.is_inside(file));
                wanted.entry(repo).or_default().extend(files.cloned());
            }
        }
        let mut there = FilesThere::new();
        for place in self.places {
            if let Some(files) = wanted.remove(&place.repo) {
                there.insert(place.repo.clone(), self.which_are_in(place, files));
            }
        }
        there
    }

    fn which_are_in(&self, place: &Place, files: BTreeSet<String>) -> BTreeSet<String> {
        if place.is_plain {
            let is_there = |file: &String| place.folder.join(file).is_file();
            return files.into_iter().filter(is_there).collect();
        }
        objects::files_in(self.git, &place.folder, HEAD, &files)
            .inspect_err(|error| tracing::warn!(%error, "can't read which files are in HEAD"))
            .unwrap_or_default()
    }

    fn is_inside(&self, file: &str) -> bool {
        self.inside.is_none_or(|path| is_in(file, path))
    }

    fn suggestion(&self, own: Candidate, there: &FilesThere) -> Option<Suggestion> {
        let in_the_repo = own.repo.as_ref().and_then(|repo| there.get(repo));
        let had_files = !own.files.is_empty();
        let is_there = |file: &String| in_the_repo.is_some_and(|files| files.contains(file));
        let mut files: Vec<String> = own.files.into_iter().filter(is_there).collect();
        let is_about_your_line = matches!(own.why, WhySuggested::StillUnclear { .. });
        let lost_its_files = had_files && files.is_empty() && !is_about_your_line;
        if lost_its_files || (files.is_empty() && self.inside.is_some()) {
            return None;
        }
        files.truncate(MOST_FILES);
        let mut concepts = own.concepts;
        if let Some(repo) = own.repo.as_ref().filter(|_| concepts.is_empty()) {
            let tags = files.iter();
            concepts = tags
                .flat_map(|file| self.learner.concepts_of(repo, file))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
        }
        concepts.truncate(MOST_CONCEPTS);
        let name = own.title.or_else(|| name_of(&files, &concepts));
        let name = name.or_else(|| own.repo.as_ref().map(ToString::to_string))?;
        Some(Suggestion {
            topic: Topic {
                name,
                repo: own.repo,
                files,
                concepts,
            },
            why: own.why,
        })
    }
}

fn name_of(files: &[String], concepts: &[String]) -> Option<String> {
    match files {
        [] => concepts.first().cloned(),
        [one] => Some(one.clone()),
        [first, rest @ ..] => Some(format!("{first} and {} more", rest.len())),
    }
}

fn is_the_same(one: &Topic, other: &Topic) -> bool {
    let has_no_files = one.files.is_empty() && other.files.is_empty();
    one.repo == other.repo
        && one.files == other.files
        && (!has_no_files || one.concepts == other.concepts)
}

fn when(why: &WhySuggested) -> Option<OffsetDateTime> {
    match why {
        WhySuggested::StillUnclear { at, .. } => timestamp::parse(at),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
