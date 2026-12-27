use std::collections::{BTreeMap, BTreeSet};

use super::arm::Arm;
use super::{DefinitionFile, shipped_arms};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Repo,
    Yours,
    Shipped,
}

pub struct Arms {
    nearest: BTreeMap<String, (Place, Arm)>,
    off: BTreeSet<String>,
}

impl Arms {
    pub fn new(repo: Vec<DefinitionFile<Arm>>, yours: Vec<DefinitionFile<Arm>>) -> Arms {
        let shipped = shipped_arms().into_iter().map(|arm| (Place::Shipped, arm));
        let mut nearest = BTreeMap::new();
        for (place, arm) in shipped
            .chain(usable(yours, Place::Yours))
            .chain(usable(repo, Place::Repo))
        {
            nearest.insert(arm.name.clone(), (place, arm));
        }
        Arms {
            nearest,
            off: BTreeSet::new(),
        }
    }

    pub fn without(self, off: BTreeSet<String>) -> Arms {
        Arms { off, ..self }
    }

    pub fn for_name(&self, name: &str) -> Option<&Arm> {
        let (_, named) = self.nearest.get(name)?;
        Some(self.replacement_of(name).unwrap_or(named))
    }

    pub fn running_for(&self, name: &str) -> Option<&Arm> {
        let arm = self.for_name(name)?;
        (!self.off.contains(&arm.name)).then_some(arm)
    }

    fn replacement_of(&self, name: &str) -> Option<&Arm> {
        let replaces = |(_, arm): &&(Place, Arm)| {
            arm.replaces.as_deref() == Some(name) && !self.off.contains(&arm.name)
        };
        let nearest_place = self
            .nearest
            .values()
            .filter(replaces)
            .map(|(place, _)| *place)
            .min()?;
        let mut there = self
            .nearest
            .values()
            .filter(replaces)
            .filter(|(place, _)| *place == nearest_place)
            .map(|(_, arm)| arm);
        let first = there.next();
        if there.next().is_some() { None } else { first }
    }
}

fn usable(files: Vec<DefinitionFile<Arm>>, place: Place) -> impl Iterator<Item = (Place, Arm)> {
    files
        .into_iter()
        .filter_map(move |file| Some((place, file.read.ok()?)))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::definitions::arm;

    fn file(name: &str, fields: &str) -> DefinitionFile<Arm> {
        let path = PathBuf::from(format!("{name}.md"));
        let text = format!("---\nname: {name}\n{fields}---\nCheck.\n");
        DefinitionFile {
            name: name.to_string(),
            read: arm::parse(Path::new(&path), &text),
            path,
        }
    }

    fn prompt_and_name(arms: &Arms, name: &str) -> (String, String) {
        let arm = arms.for_name(name).unwrap();
        (arm.name.clone(), arm.shown_name.clone().unwrap_or_default())
    }

    fn named(arms: &Arms, name: &str) -> String {
        prompt_and_name(arms, name).0
    }

    #[test]
    fn the_nearest_file_with_a_name_wins() {
        let yours = || vec![file("reviewer", "shown_name: Yours\n")];
        let repos = || vec![file("reviewer", "shown_name: The repo's\n")];
        let shown = |arms: &Arms| prompt_and_name(arms, "reviewer").1;
        assert_eq!(shown(&Arms::new(vec![], vec![])), "Reviewer");
        assert_eq!(shown(&Arms::new(vec![], yours())), "Yours");
        assert_eq!(shown(&Arms::new(repos(), yours())), "The repo's");
    }

    #[test]
    fn a_broken_file_leaves_its_place_to_the_next_one() {
        let broken = vec![file("reviewer", "tool: [read]\n")];
        let arms = Arms::new(broken, vec![]);
        assert_eq!(prompt_and_name(&arms, "reviewer").1, "Reviewer");
    }

    #[test]
    fn an_arm_takes_the_place_of_the_one_it_replaces() {
        let replaces = "replaces: reviewer\n";
        let arms = Arms::new(
            vec![file("rust-reviewer", replaces)],
            vec![file("my-reviewer", replaces)],
        );
        assert_eq!(named(&arms, "reviewer"), "rust-reviewer");
        assert_eq!(named(&arms, "my-reviewer"), "my-reviewer");
        assert!(arms.for_name("reveiwer").is_none());
    }

    #[test]
    fn replaces_works_once() {
        let arms = Arms::new(
            vec![
                file("rust-reviewer", "replaces: reviewer\n"),
                file("strict-reviewer", "replaces: rust-reviewer\n"),
            ],
            vec![],
        );
        assert_eq!(named(&arms, "reviewer"), "rust-reviewer");
    }

    #[test]
    fn two_arms_in_one_place_that_replace_the_same_one_replace_nobody() {
        let replaces = "replaces: reviewer\n";
        let arms = Arms::new(
            vec![
                file("rust-reviewer", replaces),
                file("ui-reviewer", replaces),
            ],
            vec![file("my-reviewer", replaces)],
        );
        assert_eq!(named(&arms, "reviewer"), "reviewer");
    }

    #[test]
    fn the_arm_it_replaced_runs_while_an_arm_is_off() {
        let repo = vec![file("rust-reviewer", "replaces: reviewer\n")];
        let arms = Arms::new(repo, vec![]).without(BTreeSet::from(["rust-reviewer".to_string()]));
        assert_eq!(named(&arms, "reviewer"), "reviewer");
    }
}
