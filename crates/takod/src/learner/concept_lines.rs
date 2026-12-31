use std::collections::{BTreeSet, HashMap, HashSet};

use super::concepts::{Concepts, Key};
use super::events::Happened;

pub struct ConceptLines<'a> {
    pub name: String,
    pub keys: HashSet<Key>,
    pub lines: Vec<&'a Happened>,
}

impl ConceptLines<'_> {
    fn named(name: &str, keys: HashSet<Key>) -> Self {
        ConceptLines {
            name: name.to_string(),
            keys,
            lines: Vec::new(),
        }
    }
}

pub fn by_concept<'a>(concepts: &Concepts, lines: &[&'a Happened]) -> Vec<ConceptLines<'a>> {
    let saved = concepts.concepts.iter();
    let mut found: Vec<ConceptLines> = saved
        .map(|own| ConceptLines::named(&own.name, own.keys()))
        .collect();
    let mut place_of: HashMap<Key, usize> = HashMap::new();
    for (place, own) in found.iter().enumerate() {
        for key in &own.keys {
            place_of.entry(key.clone()).or_insert(place);
        }
    }
    for happened in lines {
        let mut places = BTreeSet::new();
        for name in &happened.event.concepts {
            let key = Key::of(name);
            let place = place_of.entry(key.clone()).or_insert_with(|| {
                found.push(ConceptLines::named(name, HashSet::from([key])));
                found.len() - 1
            });
            places.insert(*place);
        }
        for place in places {
            found[place].lines.push(happened);
        }
    }
    found
}
