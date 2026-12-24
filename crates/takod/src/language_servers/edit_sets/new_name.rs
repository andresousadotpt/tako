use tako_protocol::language_server::{EditBase, EditSet, TextPlace, TextSpan};
use tako_protocol::name_match::is_part_of_a_word;

use super::spans::applied;
use crate::language_servers::documents::small;

const DECLARES_A_NAME: [&str; 6] = ["let ", "let mut ", "const ", "static ", "fn ", "type "];

pub fn new_name(set: &EditSet, before: &str) -> Option<TextSpan> {
    let [file] = set.files.as_slice() else {
        return None;
    };
    if !matches!(file.base, EditBase::Version(_)) {
        return None;
    }
    let after = applied(before, &file.edits);
    let old = declared_names(before);
    let mut names = declared_names(&after).into_iter().filter(|(name, _)| {
        let count =
            |names: &[(&str, TextSpan)]| names.iter().filter(|(old, _)| old == name).count();
        count(&old) == 0
    });
    let first = names.next();
    first
        .filter(|_| names.next().is_none())
        .map(|(_, span)| span)
}

fn declared_names(text: &str) -> Vec<(&str, TextSpan)> {
    let lines = text.lines().enumerate();
    lines
        .flat_map(|(number, line)| {
            let keywords = DECLARES_A_NAME.iter();
            keywords.flat_map(move |keyword| names_after(keyword, line, small(number)))
        })
        .collect()
}

fn names_after<'a>(
    keyword: &'static str,
    line: &'a str,
    number: u32,
) -> impl Iterator<Item = (&'a str, TextSpan)> {
    let found = line.match_indices(keyword);
    found.filter_map(move |(at, _)| {
        let starts_a_word = !line[..at]
            .chars()
            .next_back()
            .is_some_and(is_part_of_a_word);
        let start = at + keyword.len();
        let rest = &line[start..];
        let length = rest
            .find(|letter| !is_part_of_a_word(letter))
            .unwrap_or(rest.len());
        let name = &rest[..length];
        let place = |column| TextPlace {
            line: number,
            column: small(column),
        };
        let span = TextSpan {
            start: place(start),
            end: place(start + length),
        };
        (starts_a_word && !name.is_empty() && name != "mut").then_some((name, span))
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::language_server::{FileEdits, SpanEdit};

    use super::*;

    const BEFORE: &str = "fn main() {\n    let a = one(2 * 3);\n}\n";

    fn place(line: u32, column: u32) -> TextPlace {
        TextPlace { line, column }
    }

    fn named(edits: &[(TextPlace, TextPlace, &str)]) -> Option<TextSpan> {
        let edits = edits.iter().map(|(start, end, text)| SpanEdit {
            span: TextSpan {
                start: *start,
                end: *end,
            },
            text: text.to_string(),
        });
        let file = FileEdits {
            path: PathBuf::from("/work/main.rs"),
            base: EditBase::Version(1),
            rename_from: None,
            edits: edits.collect(),
        };
        let set = EditSet {
            files: vec![file],
            new_name: None,
        };
        new_name(&set, BEFORE)
    }

    #[test]
    fn the_name_a_refactoring_made_is_the_only_new_one() {
        let (start, name) = (place(1, 4), (place(1, 16), place(1, 21)));
        let variable = named(&[
            (start, start, "let var_name = 2 * 3;\n    "),
            (name.0, name.1, "var_name"),
        ]);
        let expected = TextSpan {
            start: place(1, 8),
            end: place(1, 16),
        };
        assert_eq!(variable, Some(expected));
        let end = place(3, 0);
        let function = named(&[(end, end, "\nfn fun_name() -> i32 {\n    2 * 3\n}\n")]);
        assert_eq!(function.map(|name| name.start), Some(place(4, 3)));
    }

    #[test]
    fn no_new_name_or_more_than_one_is_nothing() {
        let start = place(1, 4);
        assert_eq!(named(&[(start, start, "outlet b;")]), None);
        assert_eq!(named(&[(start, start, "let b = 1; let c = 2; ")]), None);
    }
}
