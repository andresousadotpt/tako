#[cfg(target_os = "macos")]
mod grammar;
#[cfg(not(target_os = "macos"))]
mod no_grammar;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;

#[cfg(target_os = "macos")]
pub use self::grammar::Grammar;
#[cfg(not(target_os = "macos"))]
pub use self::no_grammar::Grammar;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    Rust,
    JavaScript,
    Python,
    Go,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    pub language: Language,
    pub defined: BTreeSet<String>,
    pub defined_in_changed_lines: BTreeSet<String>,
    pub used_in_changed_lines: BTreeSet<String>,
}

impl Names {
    pub fn none_in(language: Language) -> Names {
        Names {
            language,
            defined: BTreeSet::new(),
            defined_in_changed_lines: BTreeSet::new(),
            used_in_changed_lines: BTreeSet::new(),
        }
    }
}

pub struct Source<'a> {
    pub text: &'a str,
    pub changed_lines: &'a [Range<usize>],
}

impl Source<'_> {
    pub fn is_changed(&self, line: usize) -> bool {
        let next = self
            .changed_lines
            .partition_point(|lines| lines.end <= line);
        self.changed_lines
            .get(next)
            .is_some_and(|lines| lines.contains(&line))
    }
}

pub type NamesByPath<'a> = BTreeMap<&'a str, &'a Names>;
type Name<'a> = (Language, &'a str);

pub fn count_users(files: &NamesByPath) -> BTreeMap<String, usize> {
    let users = users_of_each_name(files);
    let defined_once = names_defined_in_one_file(files);
    let users_of_file = |path: &str, names: &Names| {
        let users: HashSet<&str> = names
            .defined_in_changed_lines
            .iter()
            .map(|name| (names.language, name.as_str()))
            .filter(|name| defined_once.contains(name))
            .filter_map(|name| users.get(&name))
            .flatten()
            .copied()
            .filter(|user| *user != path)
            .collect();
        users.len()
    };
    files
        .iter()
        .map(|(path, names)| (path.to_string(), users_of_file(path, names)))
        .filter(|(_, users)| *users > 0)
        .collect()
}

fn users_of_each_name<'a>(files: &NamesByPath<'a>) -> HashMap<Name<'a>, Vec<&'a str>> {
    let mut users: HashMap<Name, Vec<&str>> = HashMap::new();
    for (path, names) in files {
        for name in &names.used_in_changed_lines {
            users.entry((names.language, name)).or_default().push(path);
        }
    }
    users
}

fn names_defined_in_one_file<'a>(files: &NamesByPath<'a>) -> HashSet<Name<'a>> {
    let mut definitions: HashMap<Name, usize> = HashMap::new();
    for names in files.values() {
        for name in &names.defined {
            *definitions.entry((names.language, name)).or_default() += 1;
        }
    }
    definitions
        .into_iter()
        .filter(|(_, files)| *files == 1)
        .map(|(name, _)| name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    fn defines(names: &[&str]) -> Names {
        Names {
            defined: set(names),
            defined_in_changed_lines: set(names),
            ..Names::none_in(Language::Rust)
        }
    }

    fn uses(names: &[&str]) -> Names {
        Names {
            used_in_changed_lines: set(names),
            ..Names::none_in(Language::Rust)
        }
    }

    fn users(files: &[(&str, Names)]) -> Vec<(String, usize)> {
        let files: NamesByPath = files.iter().map(|(path, names)| (*path, names)).collect();
        count_users(&files).into_iter().collect()
    }

    fn counted(path: &str, users: usize) -> (String, usize) {
        (path.to_string(), users)
    }

    #[test]
    fn counts_each_file_that_uses_a_name_once() {
        let files = [
            ("client.rs", defines(&["retry", "send"])),
            ("index.rs", uses(&["retry", "send"])),
            ("list.rs", uses(&["send"])),
            ("other.rs", uses(&["print"])),
        ];
        assert_eq!(users(&files), [counted("client.rs", 2)]);
    }

    #[test]
    fn a_name_used_only_in_its_own_file_doesnt_count() {
        let alone = Names {
            used_in_changed_lines: set(&["retry"]),
            ..defines(&["retry"])
        };
        assert_eq!(users(&[("client.rs", alone)]), []);
    }

    #[test]
    fn a_name_defined_in_two_files_doesnt_count() {
        let files = [
            ("a.rs", defines(&["new", "retry"])),
            ("b.rs", defines(&["new"])),
            ("c.rs", uses(&["new"])),
            ("d.rs", uses(&["retry"])),
        ];
        assert_eq!(users(&files), [counted("a.rs", 1)]);
    }

    #[test]
    fn a_second_definition_in_an_unchanged_line_counts_as_one() {
        let unchanged = Names {
            defined_in_changed_lines: BTreeSet::new(),
            ..defines(&["new"])
        };
        let files = [
            ("a.rs", defines(&["new"])),
            ("b.rs", unchanged),
            ("c.rs", uses(&["new"])),
        ];
        assert_eq!(users(&files), []);
    }

    #[test]
    fn a_name_defined_in_an_unchanged_line_doesnt_count() {
        let unchanged = Names {
            defined_in_changed_lines: BTreeSet::new(),
            ..defines(&["retry"])
        };
        let files = [("a.rs", unchanged), ("b.rs", uses(&["retry"]))];
        assert_eq!(users(&files), []);
    }

    #[test]
    fn a_name_in_another_language_is_another_name() {
        let in_python = |names: Names| Names {
            language: Language::Python,
            ..names
        };
        let files = [
            ("client.rs", defines(&["send"])),
            ("client.py", in_python(defines(&["send"]))),
            ("list.rs", uses(&["send"])),
            ("list.py", in_python(uses(&["send"]))),
            ("main.py", in_python(uses(&["send"]))),
        ];
        assert_eq!(
            users(&files),
            [counted("client.py", 2), counted("client.rs", 1)]
        );
    }

    #[test]
    fn a_line_is_changed_when_a_range_holds_it() {
        let source = Source {
            text: "",
            changed_lines: &[1..3, 3..4, 6..7],
        };
        let changed: Vec<usize> = (0..8).filter(|line| source.is_changed(*line)).collect();
        assert_eq!(changed, [1, 2, 3, 6]);
    }
}
