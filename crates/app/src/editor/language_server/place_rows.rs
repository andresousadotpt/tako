use std::fs;

use gpui::SharedString;
use tako_protocol::language_server::FilePlace;

use crate::editor::folders::SessionFolders;
use crate::editor::open_files::shown_path;

pub struct PlaceRows {
    pub(super) rows: Vec<Row>,
    pub(super) total: usize,
    places: Vec<FilePlace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    File(FileRow),
    Place(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRow {
    pub badge: Option<String>,
    pub path: SharedString,
    pub places: usize,
}

impl PlaceRows {
    pub fn new(places: Vec<FilePlace>, total: usize, folders: &SessionFolders) -> PlaceRows {
        let mut rows = Vec::new();
        let mut next = 0;
        for in_one_file in places.chunk_by(|one, other| one.path == other.path) {
            let path = &in_one_file[0].path;
            let real_path = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
            let place = folders.place_of(&real_path);
            rows.push(Row::File(FileRow {
                path: shown_path(place.as_ref(), &real_path),
                badge: place.map(|place| place.folder.badge),
                places: in_one_file.len(),
            }));
            rows.extend((next..next + in_one_file.len()).map(Row::Place));
            next += in_one_file.len();
        }
        PlaceRows {
            rows,
            total,
            places,
        }
    }

    pub fn places(&self) -> &[FilePlace] {
        &self.places
    }

    pub fn files(&self) -> usize {
        let files = self.rows.iter();
        files.filter(|row| matches!(row, Row::File(_))).count()
    }

    pub fn row_of(&self, place: usize) -> usize {
        let rows = &mut self.rows.iter();
        rows.position(|row| *row == Row::Place(place))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::language_server::{LineSpan, TextPlace};

    use super::*;

    fn place(path: &str, line: u32) -> FilePlace {
        FilePlace {
            path: PathBuf::from(path),
            at: TextPlace { line, column: 0 },
            text: "sleep()".to_string(),
            name: LineSpan { start: 0, end: 5 },
        }
    }

    fn file(path: &'static str, places: usize) -> Row {
        Row::File(FileRow {
            badge: None,
            path: path.into(),
            places,
        })
    }

    #[test]
    fn each_file_shows_once_above_its_places() {
        let places = vec![place("/a.ts", 1), place("/a.ts", 4), place("/b.ts", 0)];
        let shown = PlaceRows::new(places, 3, &SessionFolders::default());
        let expected = [
            file("/a.ts", 2),
            Row::Place(0),
            Row::Place(1),
            file("/b.ts", 1),
            Row::Place(2),
        ];
        assert_eq!(shown.rows, expected);
        assert_eq!((shown.files(), shown.row_of(2)), (2, 4));
    }
}
