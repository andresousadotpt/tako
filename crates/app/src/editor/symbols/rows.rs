use std::collections::BTreeSet;
use std::ops::Range;

use tako_protocol::language_server::{FileSymbol, SymbolKind, TextPlace};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub path: Vec<usize>,
    pub name: String,
    pub kind: SymbolKind,
    pub at: TextPlace,
    pub is_open: Option<bool>,
    pub lit: Option<Range<usize>>,
}

pub type Closed = BTreeSet<Vec<usize>>;

pub fn rows(symbols: &[FileSymbol], filter: &str, closed: &Closed) -> Vec<Row> {
    let filter: Vec<char> = filter.trim().chars().flat_map(char::to_lowercase).collect();
    let mut rows = Vec::new();
    add(symbols, &[], &filter, closed, &mut rows);
    rows
}

pub fn first_match(rows: &[Row]) -> usize {
    rows.iter()
        .position(|row| row.lit.is_some())
        .unwrap_or_default()
}

fn add(
    symbols: &[FileSymbol],
    above: &[usize],
    filter: &[char],
    closed: &Closed,
    rows: &mut Vec<Row>,
) {
    for (index, symbol) in symbols.iter().enumerate() {
        let path = [above, &[index]].concat();
        let lit = part_that_matches(&symbol.name, filter);
        let is_closed = filter.is_empty() && closed.contains(&path);
        let row = rows.len();
        rows.push(Row {
            path: path.clone(),
            name: symbol.name.clone(),
            kind: symbol.kind,
            at: symbol.at,
            is_open: None,
            lit: lit.clone(),
        });
        if !is_closed {
            add(&symbol.children, &path, filter, closed, rows);
        }
        let has_rows_inside = rows.len() > row + 1;
        let is_a_match = filter.is_empty() || lit.is_some();
        if !is_a_match && !has_rows_inside {
            rows.truncate(row);
        } else if is_closed || has_rows_inside {
            rows[row].is_open = (!symbol.children.is_empty()).then_some(!is_closed);
        }
    }
}

fn part_that_matches(name: &str, filter: &[char]) -> Option<Range<usize>> {
    if filter.is_empty() {
        return None;
    }
    let starts = name.char_indices().map(|(start, _)| start);
    starts
        .filter_map(|start| Some(start..start + matching_length(&name[start..], filter)?))
        .next()
}

fn matching_length(text: &str, filter: &[char]) -> Option<usize> {
    let mut wanted = filter.iter();
    for (index, letter) in text.char_indices() {
        if wanted.as_slice().is_empty() {
            return Some(index);
        }
        if !letter
            .to_lowercase()
            .all(|small| wanted.next() == Some(&small))
        {
            return None;
        }
    }
    wanted.as_slice().is_empty().then_some(text.len())
}

#[cfg(test)]
mod tests {
    use tako_protocol::language_server::TextSpan;

    use super::*;

    fn symbol(name: &str, children: Vec<FileSymbol>) -> FileSymbol {
        FileSymbol {
            name: name.to_string(),
            kind: SymbolKind::Property,
            span: TextSpan::default(),
            at: TextPlace::default(),
            children,
        }
    }

    fn queue() -> Vec<FileSymbol> {
        let names = |names: &[&str]| names.iter().map(|name| symbol(name, Vec::new())).collect();
        vec![
            symbol("QueueOptions", names(&["tries", "maxItems"])),
            symbol("SyncQueue", names(&["items", "flush"])),
        ]
    }

    fn shown(filter: &str, closed: &Closed) -> Vec<String> {
        let rows = rows(&queue(), filter, closed);
        rows.iter()
            .map(|row| {
                let mark = match row.is_open {
                    Some(true) => "v ",
                    Some(false) => "> ",
                    None => "",
                };
                let lit = row.lit.clone().map(|lit| format!(" [{}]", &row.name[lit]));
                let indent = "  ".repeat(row.path.len() - 1);
                format!("{indent}{mark}{}{}", row.name, lit.unwrap_or_default())
            })
            .collect()
    }

    #[test]
    fn every_level_is_open_at_first() {
        let expected = [
            "v QueueOptions",
            "  tries",
            "  maxItems",
            "v SyncQueue",
            "  items",
            "  flush",
        ];
        assert_eq!(shown("", &Closed::new()), expected);
    }

    #[test]
    fn a_closed_name_hides_what_is_inside() {
        let closed = Closed::from([vec![0]]);
        let expected = ["> QueueOptions", "v SyncQueue", "  items", "  flush"];
        assert_eq!(shown("", &closed), expected);
    }

    #[test]
    fn a_filter_keeps_the_matches_and_the_names_around_them() {
        let expected = [
            "v QueueOptions",
            "  maxItems [Items]",
            "v SyncQueue",
            "  items [items]",
        ];
        for filter in ["items", " ITEMS "] {
            assert_eq!(shown(filter, &Closed::from([vec![0]])), expected);
        }
        assert_eq!(shown("syncq", &Closed::new()), ["SyncQueue [SyncQ]"]);
        assert_eq!(shown("flsh", &Closed::new()), Vec::<String>::new());
    }

    #[test]
    fn the_first_match_is_the_first_lit_row() {
        let rows = rows(&queue(), "items", &Closed::new());
        assert_eq!(first_match(&rows), 1);
        assert_eq!(first_match(&[]), 0);
    }

    #[test]
    fn a_match_keeps_whole_letters() {
        let part = |name: &str, filter: &str| {
            let filter: Vec<char> = filter.chars().flat_map(char::to_lowercase).collect();
            part_that_matches(name, &filter).map(|part| name[part].to_string())
        };
        assert_eq!(part("aÉté", "ét").as_deref(), Some("Ét"));
        assert_eq!(part("🐙İx", "İ").as_deref(), Some("İ"));
        assert_eq!(part("ab", "abc"), None);
        assert_eq!(part("İ", "i"), None);
    }
}
