use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lsp_types::{GotoDefinitionResponse, Location, Range as ServerRange};
use tako_protocol::language_server::{FilePlace, LineSpan, MAX_PLACES, PlaceKind, TextPlace};

use super::answers::{file_path, text_on_disk};
use super::documents::{byte_column, floor_char_boundary, small};

const LONGEST_LINE: usize = 300;
const BEFORE_THE_NAME: usize = 100;
const CUT: &str = "…";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoundPlaces {
    pub total: usize,
    pub places: Vec<FilePlace>,
}

pub trait Files {
    fn open_text(&self, path: &Path) -> Option<Arc<str>>;
    fn shown_path(&self, path: &Path) -> PathBuf;
}

struct Found {
    path: PathBuf,
    range: ServerRange,
}

pub fn locations(answer: Option<GotoDefinitionResponse>) -> Vec<Location> {
    match answer {
        None => Vec::new(),
        Some(GotoDefinitionResponse::Scalar(location)) => vec![location],
        Some(GotoDefinitionResponse::Array(locations)) => locations,
        Some(GotoDefinitionResponse::Link(links)) => links
            .into_iter()
            .map(|link| Location::new(link.target_uri, link.target_selection_range))
            .collect(),
    }
}

pub fn without(mut uses: Vec<Location>, definitions: &[Location]) -> Vec<Location> {
    uses.retain(|found| {
        !definitions.iter().any(|definition| {
            definition.uri == found.uri && definition.range.start == found.range.start
        })
    });
    uses
}

pub fn found_places(kind: PlaceKind, locations: Vec<Location>, files: &impl Files) -> FoundPlaces {
    let mut found: Vec<Found> = locations
        .into_iter()
        .filter_map(|location| {
            Some(Found {
                path: file_path(&location.uri)?,
                range: location.range,
            })
        })
        .collect();
    match kind {
        PlaceKind::Definition => group_by_file(&mut found),
        PlaceKind::Declaration
        | PlaceKind::TypeDefinition
        | PlaceKind::Implementation
        | PlaceKind::Uses => found.sort_by(|a, b| {
            (&a.path, a.range.start, a.range.end).cmp(&(&b.path, b.range.start, b.range.end))
        }),
    }
    found.dedup_by(|a, b| a.path == b.path && a.range.start == b.range.start);
    let total = found.len();
    found.truncate(MAX_PLACES);
    let places = found
        .chunk_by(|a, b| a.path == b.path)
        .flat_map(|in_one_file| places_in(in_one_file, files))
        .collect();
    FoundPlaces { total, places }
}

fn group_by_file(found: &mut [Found]) {
    let mut order: HashMap<PathBuf, usize> = HashMap::new();
    for place in found.iter() {
        let next = order.len();
        order.entry(place.path.clone()).or_insert(next);
    }
    found.sort_by_key(|place| order[&place.path]);
}

fn places_in(found: &[Found], files: &impl Files) -> Vec<FilePlace> {
    let Some(path) = found.first().map(|first| &first.path) else {
        return Vec::new();
    };
    let text = files.open_text(path).unwrap_or_else(|| text_on_disk(path));
    let lines: Vec<&str> = text.lines().collect();
    let shown_path = files.shown_path(path);
    found
        .iter()
        .map(|place| {
            let line_number = place.range.start.line;
            let line = lines.get(line_number as usize).copied().unwrap_or_default();
            let name = name_in(line, place.range);
            let (text, shown_name) = shown_line(line, &name);
            FilePlace {
                path: shown_path.clone(),
                at: TextPlace {
                    line: line_number,
                    column: small(name.start),
                },
                text,
                name: shown_name,
            }
        })
        .collect()
}

fn name_in(line: &str, range: ServerRange) -> Range<usize> {
    let start = byte_column(line, range.start.character);
    let is_on_one_line = range.start.line == range.end.line;
    let end = if is_on_one_line {
        byte_column(line, range.end.character)
    } else {
        start
    };
    start..end.max(start)
}

fn shown_line(line: &str, name: &Range<usize>) -> (String, LineSpan) {
    let indent = line.len() - line.trim_start().len();
    let first = indent.min(name.start);
    let is_long = line.len() - first > LONGEST_LINE;
    let start = if is_long && name.start - first > BEFORE_THE_NAME {
        floor_char_boundary(line, name.start - BEFORE_THE_NAME)
    } else {
        first
    };
    let end = floor_char_boundary(line, start + LONGEST_LINE);
    let cut_before = if start > first { CUT } else { "" };
    let cut_after = if end < line.len() { CUT } else { "" };
    let text = format!("{cut_before}{}{cut_after}", &line[start..end]);
    let place = |column: usize| small(cut_before.len() + column.clamp(start, end) - start);
    let name = LineSpan {
        start: place(name.start),
        end: place(name.end),
    };
    (text, name)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use lsp_types::{Position, Url};

    use super::*;

    struct OpenFile {
        path: PathBuf,
        text: &'static str,
    }

    impl Files for OpenFile {
        fn open_text(&self, path: &Path) -> Option<Arc<str>> {
            (path == self.path).then(|| Arc::from(self.text))
        }

        fn shown_path(&self, path: &Path) -> PathBuf {
            path.to_path_buf()
        }
    }

    fn location(path: &Path, line: u32, start: u32, end: u32) -> Location {
        let range = ServerRange::new(Position::new(line, start), Position::new(line, end));
        Location::new(Url::from_file_path(path).unwrap(), range)
    }

    fn lines(found: &FoundPlaces) -> Vec<(&str, u32)> {
        let name = |place: &FilePlace| place.path.file_name().unwrap().to_str().unwrap().len();
        found
            .places
            .iter()
            .map(|place| {
                let path = place.path.to_str().unwrap();
                (&path[path.len() - name(place)..], place.at.line)
            })
            .collect()
    }

    fn nothing_open() -> OpenFile {
        OpenFile {
            path: PathBuf::new(),
            text: "",
        }
    }

    #[test]
    fn a_place_counts_bytes_in_the_text_you_have_open_or_the_one_on_disk() {
        let folder = tempfile::tempdir().unwrap();
        let [on_disk, open, gone] =
            ["disk.rs", "open.rs", "gone.rs"].map(|name| folder.path().join(name));
        fs::write(&on_disk, "\n🐙 a").unwrap();
        fs::write(&open, "old").unwrap();
        let answer = vec![
            location(&on_disk, 1, 3, 4),
            location(&open, 0, 2, 3),
            location(&gone, 4, 2, 3),
        ];
        let files = OpenFile {
            path: open,
            text: "é a",
        };
        let found = found_places(PlaceKind::Definition, answer, &files);
        let columns: Vec<TextPlace> = found.places.iter().map(|place| place.at).collect();
        let place = |line, column| TextPlace { line, column };
        assert_eq!(columns, [place(1, 5), place(0, 3), place(4, 0)]);
        assert_eq!(found.places[1].text, "é a");
        assert_eq!(found.places[1].name, LineSpan { start: 3, end: 4 });
    }

    #[test]
    fn a_place_that_isnt_a_file_is_left_out() {
        let library = Location::new(
            Url::parse("bundled:///lib.d.ts").unwrap(),
            ServerRange::default(),
        );
        let answer = locations(Some(GotoDefinitionResponse::Scalar(library)));
        let found = found_places(PlaceKind::Definition, answer, &nothing_open());
        assert_eq!(found, FoundPlaces::default());
        assert_eq!(locations(None), Vec::new());
    }

    #[test]
    fn uses_go_by_path_and_definitions_keep_the_servers_order_with_each_file_together() {
        let (a, b) = (Path::new("/work/a.rs"), Path::new("/work/b.rs"));
        let answer = || {
            vec![
                location(b, 9, 0, 1),
                location(a, 3, 0, 1),
                location(b, 2, 0, 1),
                location(b, 2, 0, 1),
            ]
        };
        let uses = found_places(PlaceKind::Uses, answer(), &nothing_open());
        assert_eq!(lines(&uses), [("a.rs", 3), ("b.rs", 2), ("b.rs", 9)]);
        assert_eq!(uses.total, 3);
        let definitions = found_places(PlaceKind::Definition, answer(), &nothing_open());
        assert_eq!(lines(&definitions), [("b.rs", 9), ("b.rs", 2), ("a.rs", 3)]);
    }

    #[test]
    fn too_many_uses_are_counted_and_cut() {
        let answer = (0..1_204)
            .map(|line| location(Path::new("/work/a.rs"), line, 0, 1))
            .collect();
        let found = found_places(PlaceKind::Uses, answer, &nothing_open());
        assert_eq!((found.total, found.places.len()), (1_204, MAX_PLACES));
    }

    #[test]
    fn the_definition_isnt_a_use_and_an_import_is() {
        let (time, net) = (Path::new("/work/time.ts"), Path::new("/work/net.ts"));
        let definition = location(time, 0, 16, 21);
        let import = location(net, 0, 9, 14);
        let uses = vec![definition.clone(), import.clone()];
        assert_eq!(without(uses, &[definition]), [import]);
    }

    #[test]
    fn a_line_shows_without_its_indent() {
        let name = LineSpan { start: 6, end: 11 };
        assert_eq!(
            shown_line("    await sleep(1)", &(10..15)),
            ("await sleep(1)".to_string(), name)
        );
        let at_the_start = LineSpan::default();
        assert_eq!(
            shown_line("  a", &(0..0)),
            ("  a".to_string(), at_the_start)
        );
    }

    #[test]
    fn a_long_line_shows_the_part_around_the_name() {
        let line = format!("{}sleep{}", "é".repeat(400), "é".repeat(400));
        let (text, name) = shown_line(&line, &(800..805));
        assert!(text.len() <= LONGEST_LINE + 2 * CUT.len());
        assert!(text.starts_with(CUT) && text.ends_with(CUT));
        assert_eq!(&text[name.start as usize..name.end as usize], "sleep");
    }
}
