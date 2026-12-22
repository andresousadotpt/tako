use std::collections::HashMap;

use tako_protocol::worktree::ChangedFile;

use super::{Group, Order, StoryFile};

pub fn order(file: &StoryFile, changed: &[ChangedFile]) -> Option<Order> {
    let mut unplaced = Unplaced::all(changed);
    let main = unplaced.place(&file.main);
    let mut side_effects: Vec<Group> = file
        .side_effects
        .iter()
        .map(|group| Group {
            what: group.what.clone(),
            paths: unplaced.place(&group.paths),
        })
        .filter(|group| !group.paths.is_empty())
        .collect();
    let says_only_side_effects = file.main.is_empty() && !side_effects.is_empty();
    side_effects.extend(unplaced.rest());
    let keeps_its_order = !main.is_empty() || says_only_side_effects;
    keeps_its_order.then_some(Order { main, side_effects })
}

struct Unplaced<'a> {
    changed: &'a [ChangedFile],
    index_of: HashMap<&'a str, usize>,
    is_placed: Vec<bool>,
}

impl<'a> Unplaced<'a> {
    fn all(changed: &'a [ChangedFile]) -> Unplaced<'a> {
        let old_names = changed.iter().enumerate().filter_map(|(index, file)| {
            let old_path = file.old_path.as_deref()?;
            Some((old_path, index))
        });
        let names = changed.iter().enumerate();
        Unplaced {
            changed,
            index_of: old_names
                .chain(names.map(|(index, file)| (file.path.as_str(), index)))
                .collect(),
            is_placed: vec![false; changed.len()],
        }
    }

    fn place(&mut self, paths: &[String]) -> Vec<String> {
        paths
            .iter()
            .filter_map(|path| self.place_one(path))
            .collect()
    }

    fn place_one(&mut self, path: &str) -> Option<String> {
        let index = *self.index_of.get(path)?;
        let was_placed = std::mem::replace(&mut self.is_placed[index], true);
        (!was_placed).then(|| self.changed[index].path.clone())
    }

    fn rest(self) -> impl Iterator<Item = Group> {
        self.changed
            .iter()
            .zip(self.is_placed)
            .filter(|(_, is_placed)| !is_placed)
            .map(|(file, _)| Group::of_one(&file.path))
    }
}

#[cfg(test)]
mod tests {
    use super::super::samples::{changed, renamed, story_file};
    use super::*;

    fn check(yaml: &str, files: &[ChangedFile]) -> Option<(String, String)> {
        let order = order(&story_file(yaml), files)?;
        let groups: Vec<String> = order.side_effects.iter().map(shown).collect();
        Some((order.main.join(" "), groups.join(", ")))
    }

    fn shown(group: &Group) -> String {
        let paths = group.paths.join(" ");
        match &group.what {
            Some(what) => format!("{what}: {paths}"),
            None => paths,
        }
    }

    fn placed(main: &str, side_effects: &str) -> Option<(String, String)> {
        Some((main.to_string(), side_effects.to_string()))
    }

    fn files(paths: &[&str]) -> Vec<ChangedFile> {
        paths.iter().map(|path| changed(path)).collect()
    }

    #[test]
    fn a_changed_file_goes_where_the_file_put_it() {
        let yaml = "main: [c.rs, a.rs]\nside_effects: [{what: 2 tests, paths: [d.rs, b.rs]}, e.rs]";
        let files = files(&["a.rs", "b.rs", "c.rs", "d.rs", "e.rs"]);
        assert_eq!(
            check(yaml, &files),
            placed("c.rs a.rs", "2 tests: d.rs b.rs, e.rs")
        );
    }

    #[test]
    fn a_file_named_twice_shows_at_the_first_place_and_main_wins() {
        let yaml = "side_effects: [a.rs, b.rs, {what: Again, paths: [b.rs, c.rs]}, b.rs]\nmain: [a.rs, a.rs]";
        let files = files(&["a.rs", "b.rs", "c.rs"]);
        assert_eq!(check(yaml, &files), placed("a.rs", "b.rs, Again: c.rs"));
    }

    #[test]
    fn a_path_with_no_change_shows_nothing() {
        let yaml = "main: [a.rs, gone.rs]\nside_effects: [{what: Gone, paths: [x.rs]}, y.rs]";
        assert_eq!(check(yaml, &files(&["a.rs"])), placed("a.rs", ""));
    }

    #[test]
    fn a_file_with_no_entry_goes_to_the_end_of_the_side_effects() {
        let yaml = "main: [b.rs]\nside_effects: [d.rs]";
        let files = files(&["a.rs", "b.rs", "c.rs", "d.rs"]);
        assert_eq!(check(yaml, &files), placed("b.rs", "d.rs, a.rs, c.rs"));
    }

    #[test]
    fn the_old_name_of_a_renamed_file_shows_the_new_one() {
        let files = [changed("a.rs"), renamed("old.rs", "new.rs")];
        assert_eq!(check("main: [old.rs]", &files), placed("new.rs", "a.rs"));
        assert_eq!(
            check("main: [new.rs, old.rs]", &files),
            placed("new.rs", "a.rs")
        );
    }

    #[test]
    fn a_new_file_with_the_old_name_of_a_renamed_one_wins() {
        let files = [renamed("a.rs", "b.rs"), changed("a.rs")];
        assert_eq!(check("main: [a.rs]", &files), placed("a.rs", "b.rs"));
    }

    #[test]
    fn a_file_with_no_main_change_left_gives_no_order() {
        let files = files(&["a.rs"]);
        for yaml in [
            "{}",
            "main: [gone.rs]",
            "main: [gone.rs]\nside_effects: [a.rs]",
            "side_effects: [gone.rs]",
        ] {
            assert_eq!(check(yaml, &files), None, "{yaml}");
        }
    }

    #[test]
    fn a_file_that_names_only_side_effects_keeps_its_order() {
        let files = files(&["a.rs", "b.rs"]);
        assert_eq!(
            check("side_effects: [b.rs]", &files),
            placed("", "b.rs, a.rs")
        );
    }
}
