use tako_protocol::storage::RepoId;
use tako_protocol::trace::{MapFile, Trace};

pub const BOX_HEIGHT: f32 = 38.;
pub const CARD_WIDTH: f32 = 300.;
pub const CARD_HEIGHT: f32 = 84.;
pub const MARK: f32 = 20.;
pub const BEFORE_THE_MARK: f32 = 13.;
const BOX_WIDTH: f32 = 196.;
const BETWEEN_BOXES: f32 = 30.;
const EDGE: f32 = 12.;
const HEAD: f32 = 44.;
const FOOT: f32 = 22.;
const LEAST_COLUMN: f32 = 200.;
const LEFT_OF_A_BOX: f32 = 14.;
const RIGHT_OF_A_BOX: f32 = BEFORE_THE_MARK + MARK + 5.;
const AROUND_A_BOX: f32 = 14.;
const LANE: f32 = 5.;
const CARD_GAP: f32 = 8.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FileBox {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    column: usize,
    row: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub repo: RepoId,
    pub left: f32,
    pub width: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub columns: Vec<Column>,
    pub boxes: Vec<FileBox>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineIs {
    AHop,
    AnImport,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub is: LineIs,
    pub through: Vec<Spot>,
}

impl FileBox {
    fn right(&self) -> f32 {
        self.left + self.width
    }

    fn middle(&self) -> Spot {
        Spot {
            x: self.left + self.width / 2.,
            y: self.top + BOX_HEIGHT / 2.,
        }
    }

    pub fn mark(&self) -> Spot {
        Spot {
            x: self.right() + BEFORE_THE_MARK,
            y: self.middle().y - MARK / 2.,
        }
    }
}

impl Layout {
    pub fn of(files: &[MapFile], room: f32) -> Layout {
        let mut repos: Vec<&RepoId> = Vec::new();
        for file in files {
            if !repos.contains(&&file.repo) {
                repos.push(&file.repo);
            }
        }
        let count = repos.len().max(1) as f32;
        let between = EDGE * (count + 1.);
        let column = ((room - between) / count).max(LEAST_COLUMN);
        let left_of = |place: usize| EDGE + place as f32 * (column + EDGE);
        let width = BOX_WIDTH.min(column - LEFT_OF_A_BOX - RIGHT_OF_A_BOX);
        let inside = ((column - width) / 2.).min(column - width - RIGHT_OF_A_BOX);
        let mut rows = vec![0; repos.len()];
        let boxes: Vec<FileBox> = files
            .iter()
            .map(|file| {
                let place = repos.iter().position(|repo| **repo == file.repo);
                let place = place.unwrap_or_default();
                let row = rows[place];
                rows[place] += 1;
                FileBox {
                    left: left_of(place) + inside,
                    top: EDGE + HEAD + row as f32 * (BOX_HEIGHT + BETWEEN_BOXES),
                    width,
                    column: place,
                    row,
                }
            })
            .collect();
        let most = rows.iter().max().copied().unwrap_or_default() as f32;
        let all_rows = most * (BOX_HEIGHT + BETWEEN_BOXES) - BETWEEN_BOXES;
        let columns = repos.into_iter().enumerate();
        Layout {
            width: between + count * column,
            height: EDGE + HEAD + all_rows + FOOT + EDGE,
            columns: columns
                .map(|(place, repo)| Column {
                    repo: repo.clone(),
                    left: left_of(place),
                    width: column,
                })
                .collect(),
            boxes,
        }
    }

    pub fn lines(&self, trace: &Trace) -> Vec<Line> {
        let hops = || {
            trace
                .hops
                .windows(2)
                .map(|pair| (pair[0].file, pair[1].file))
        };
        let is_a_hop =
            |(from, to): (usize, usize)| hops().any(|hop| hop == (from, to) || hop == (to, from));
        let imports = trace.imports.iter().copied();
        let imports = imports.filter(|pair| !is_a_hop(*pair));
        let imports = imports.map(|pair| (LineIs::AnImport, 0, pair));
        let hops = hops().enumerate();
        let hops = hops.map(|(lane, pair)| (LineIs::AHop, lane, pair));
        imports
            .chain(hops)
            .filter_map(|(is, lane, (from, to))| {
                let (from, to) = (self.boxes.get(from)?, self.boxes.get(to)?);
                let through = between(from, to, is, lane as f32 * LANE);
                Some(Line { is, through })
            })
            .collect()
    }

    pub fn card(&self, file: usize) -> Option<Spot> {
        let under = self.boxes.get(file)?;
        let most = (self.width - CARD_WIDTH - CARD_GAP).max(CARD_GAP);
        let left = under.middle().x - CARD_WIDTH / 2.;
        let below = under.top + BOX_HEIGHT + CARD_GAP;
        let fits_below = below + CARD_HEIGHT <= self.height;
        Some(Spot {
            x: left.clamp(CARD_GAP, most),
            y: if fits_below {
                below
            } else {
                under.top - CARD_GAP - CARD_HEIGHT
            },
        })
    }
}

fn between(from: &FileBox, to: &FileBox, is: LineIs, lane: f32) -> Vec<Spot> {
    let (start, end) = (from.middle(), to.middle());
    if from.column != to.column {
        let (out, into) = if from.column < to.column {
            (from.right(), to.left)
        } else {
            (from.left, to.right())
        };
        let turn = (out + into) / 2. + lane;
        let corners = [
            Spot {
                x: turn,
                y: start.y,
            },
            Spot { x: turn, y: end.y },
        ];
        let corners = corners.into_iter().filter(|_| start.y != end.y);
        return std::iter::once(Spot { x: out, y: start.y })
            .chain(corners)
            .chain([Spot { x: into, y: end.y }])
            .collect();
    }
    if from.row.abs_diff(to.row) == 1 {
        let (out, into) = if from.row < to.row {
            (from.top + BOX_HEIGHT, to.top)
        } else {
            (from.top, to.top + BOX_HEIGHT)
        };
        return [out, into].map(|y| Spot { x: start.x, y }).to_vec();
    }
    let (side, turn) = match is {
        LineIs::AHop => (from.right(), from.right() + AROUND_A_BOX + lane),
        LineIs::AnImport => (from.left, from.left - AROUND_A_BOX / 2.),
    };
    [
        (side, start.y),
        (turn, start.y),
        (turn, end.y),
        (side, end.y),
    ]
    .map(|(x, y)| Spot { x, y })
    .to_vec()
}

#[cfg(test)]
mod tests {
    use tako_protocol::trace::{Hop, HowFound, TraceNow};

    use super::*;

    const ROOM: f32 = 556.;

    fn trace(repos: &[&str], hops: &[usize], imports: &[(usize, usize)]) -> Trace {
        let file = |(place, repo): (usize, &&str)| MapFile {
            repo: RepoId((*repo).to_string()),
            path: format!("src/{place}.ts"),
            lines: 80,
            you_knew_it: false,
        };
        let hop = |file: &usize| Hop {
            file: *file,
            line: 1,
            name: "push()".to_string(),
            how: HowFound::AtOnce,
        };
        Trace {
            follow: "Follow a write.".to_string(),
            files: repos.iter().enumerate().map(file).collect(),
            imports: imports.to_vec(),
            hops: hops.iter().map(hop).collect(),
            now: TraceNow::Ended,
            about_your_guess: None,
            first_change: None,
        }
    }

    fn is_level(line: &[Spot]) -> bool {
        line.windows(2)
            .all(|pair| pair[0].x == pair[1].x || pair[0].y == pair[1].y)
    }

    #[test]
    fn each_repo_has_its_column_in_the_readers_order() {
        let trace = trace(&["sync", "api", "sync", "api"], &[], &[]);
        let layout = Layout::of(&trace.files, ROOM);
        let repos: Vec<&str> = layout
            .columns
            .iter()
            .map(|own| own.repo.0.as_str())
            .collect();
        assert_eq!(repos, ["sync", "api"]);
        assert_eq!(layout.width, ROOM);
        let [first, second, third, _] = layout.boxes[..] else {
            panic!("a file has no box");
        };
        assert_eq!((first.top, first.left), (second.top, third.left));
        assert!(third.top > first.top + BOX_HEIGHT);
        assert!(second.left > first.right());
    }

    #[test]
    fn many_repos_scroll_to_the_side_and_the_mark_stays_in_its_column() {
        let trace = trace(&["a", "b", "c", "d"], &[], &[]);
        let layout = Layout::of(&trace.files, ROOM);
        assert!(layout.width > ROOM);
        for (own, column) in layout.boxes.iter().zip(&layout.columns) {
            assert!(own.left >= column.left);
            assert!(own.mark().x + MARK <= column.left + column.width);
        }
    }

    #[test]
    fn an_arrow_goes_around_the_files_between_two_hops() {
        let trace = trace(&["api", "api", "api", "sync"], &[0, 2, 1, 3], &[]);
        let layout = Layout::of(&trace.files, ROOM);
        let lines = layout.lines(&trace);
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|line| is_level(&line.through)));
        let around = &lines[0].through;
        assert!(around[1].x > layout.boxes[1].right());
        let up = &lines[1].through;
        assert_eq!(up.len(), 2);
        assert!(up[1].y < up[0].y);
        let across = &lines[2].through;
        assert_eq!(across.last().unwrap().x, layout.boxes[3].left);
    }

    #[test]
    fn an_import_has_no_line_where_a_hop_has_one() {
        let trace = trace(&["api", "api", "api"], &[1, 0], &[(0, 1), (0, 2)]);
        let layout = Layout::of(&trace.files, ROOM);
        let lines = layout.lines(&trace);
        let kinds: Vec<LineIs> = lines.iter().map(|line| line.is).collect();
        assert_eq!(kinds, [LineIs::AnImport, LineIs::AHop]);
    }

    #[test]
    fn the_card_of_a_file_stays_on_the_map() {
        let trace = trace(&["api", "api", "api", "sync"], &[], &[]);
        let layout = Layout::of(&trace.files, ROOM);
        for (file, own) in layout.boxes.iter().enumerate() {
            let card = layout.card(file).unwrap();
            assert!(
                card.x >= 0. && card.x + CARD_WIDTH <= layout.width,
                "{file}"
            );
            assert!(
                card.y >= 0. && card.y + CARD_HEIGHT <= layout.height,
                "{file}"
            );
            let covers = card.y < own.top + BOX_HEIGHT && card.y + CARD_HEIGHT > own.top;
            assert!(!covers, "{file}");
        }
    }
}
