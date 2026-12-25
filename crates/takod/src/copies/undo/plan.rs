use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use super::shown;
use crate::copies::tree::Tree;
use crate::git::changes::Change;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub paths: Vec<PathBuf>,
}

#[derive(Debug)]
pub struct Plan {
    pub units: Vec<Unit>,
}

impl Unit {
    fn single(path: &Path) -> Unit {
        Unit {
            paths: vec![path.to_path_buf()],
        }
    }

    pub fn shown(&self) -> String {
        self.paths
            .first()
            .map(|path| shown(path))
            .unwrap_or_default()
    }

    pub fn has_one_of(&self, paths: &BTreeSet<PathBuf>) -> bool {
        self.paths.iter().any(|path| paths.contains(path))
    }
}

impl Plan {
    pub fn new(now: &Tree, wanted: &Tree, renames: &[Change]) -> Plan {
        let mut changed = now.other_paths(wanted);
        let named = by_name(&changed);
        let mut units = Vec::new();
        for change in renames {
            let old = change.old_path.as_deref();
            let old = old.and_then(|old| named.get(old).cloned().flatten());
            let new = named.get(change.path.as_str()).cloned().flatten();
            let (Some(old), Some(new)) = (old, new) else {
                continue;
            };
            let is_a_move = wanted.get(&new).is_none() && now.get(&old).is_none();
            let is_inside_the_other = old.starts_with(&new) || new.starts_with(&old);
            if is_a_move && !is_inside_the_other && changed.contains(&old) {
                changed.remove(&old);
                changed.remove(&new);
                units.push(Unit {
                    paths: vec![new, old],
                });
            }
        }
        units.extend(changed.iter().map(|path| Unit::single(path)));
        Plan { units }
    }

    pub fn only(&mut self, asked: &[String], now: &Tree, wanted: &Tree) {
        let asked: HashSet<&str> = asked.iter().map(String::as_str).collect();
        let is_asked = |path: &Path| asked.contains(path.to_string_lossy().as_ref());
        let every_unit = std::mem::take(&mut self.units);
        for unit in &every_unit {
            match unit.paths.as_slice() {
                [first, ..] if is_asked(first) => self.units.push(unit.clone()),
                [_, old] if is_asked(old) => self.units.push(Unit::single(old)),
                _ => {}
            }
        }
        let in_the_way = self.standing_above(now, wanted);
        for unit in every_unit {
            if unit.has_one_of(&in_the_way) && !self.units.contains(&unit) {
                self.units.push(unit);
            }
        }
    }

    fn standing_above(&self, now: &Tree, wanted: &Tree) -> BTreeSet<PathBuf> {
        let paths = self.units.iter().flat_map(|unit| &unit.paths);
        paths
            .filter(|path| wanted.get(path).is_some())
            .flat_map(|path| path.ancestors().skip(1))
            .filter(|above| now.get(above).is_some())
            .map(Path::to_path_buf)
            .collect()
    }

    pub fn leave_alone(&mut self, is_protected: impl Fn(&Path) -> bool) -> Vec<String> {
        let protects = |unit: &Unit| unit.paths.iter().any(|path| is_protected(path));
        let (left_alone, units) = std::mem::take(&mut self.units)
            .into_iter()
            .partition(protects);
        self.units = units;
        left_alone.iter().map(Unit::shown).collect()
    }

    pub fn units_with(&self, paths: &BTreeSet<PathBuf>) -> Vec<Unit> {
        let units = self.units.iter();
        units
            .filter(|unit| unit.has_one_of(paths))
            .cloned()
            .collect()
    }
}

fn by_name(paths: &BTreeSet<PathBuf>) -> BTreeMap<String, Option<PathBuf>> {
    let mut named = BTreeMap::new();
    for path in paths {
        named
            .entry(shown(path))
            .and_modify(|known| *known = None)
            .or_insert_with(|| Some(path.clone()));
    }
    named
}
