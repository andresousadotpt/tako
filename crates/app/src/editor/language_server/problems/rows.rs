use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::SharedString;
use tako_protocol::language_server::{Problem, Severity, TextPlace};

use crate::editor::folders::Place;
use crate::editor::open_files::shown_path;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ProblemCount {
    pub all: usize,
    pub has_an_error: bool,
}

pub struct FileProblems {
    pub path: PathBuf,
    pub badge: Option<String>,
    pub shown_path: SharedString,
    pub problems: Rc<[Problem]>,
    first: usize,
}

#[derive(Default)]
pub struct ProblemRows {
    files: Vec<FileProblems>,
    count: ProblemCount,
}

pub enum Row<'a> {
    File(&'a FileProblems),
    Problem {
        number: usize,
        file: &'a FileProblems,
        problem: &'a Problem,
    },
}

impl ProblemRows {
    pub fn new(
        known: impl Iterator<Item = (PathBuf, Option<Place>, Rc<[Problem]>)>,
    ) -> ProblemRows {
        let mut rows = ProblemRows::default();
        for (path, place, problems) in known {
            let first = rows.count.all;
            rows.count.all += problems.len();
            rows.count.has_an_error |= problems
                .iter()
                .any(|problem| problem.severity == Severity::Error);
            rows.files.push(FileProblems {
                shown_path: shown_path(place.as_ref(), &path),
                badge: place.map(|place| place.folder.badge),
                path,
                problems,
                first,
            });
        }
        rows
    }

    pub fn count(&self) -> ProblemCount {
        self.count
    }

    pub fn is_file(&self, row: usize) -> bool {
        matches!(self.row(row), Some(Row::File(_)))
    }

    pub fn len(&self) -> usize {
        self.count.all + self.files.len()
    }

    pub fn row(&self, row: usize) -> Option<Row<'_>> {
        let is_at_or_above = |(index, file): (usize, &FileProblems)| file.first + index <= row;
        let index = self.last_file_where(is_at_or_above)?;
        let file = &self.files[index];
        match row - (file.first + index) {
            0 => Some(Row::File(file)),
            below => Some(Row::Problem {
                number: file.first + below - 1,
                file,
                problem: file.problems.get(below - 1)?,
            }),
        }
    }

    pub fn row_of(&self, number: usize) -> usize {
        let file = self.last_file_where(|(_, file)| file.first <= number);
        number + file.map_or(0, |index| index + 1)
    }

    pub fn problem(&self, number: usize) -> Option<(&FileProblems, &Problem)> {
        let file = &self.files[self.last_file_where(|(_, file)| file.first <= number)?];
        Some((file, file.problems.get(number - file.first)?))
    }

    pub fn number_of(&self, path: &Path, problem: &Problem, was: usize) -> Option<usize> {
        let is_it = |number: usize| {
            self.problem(number)
                .is_some_and(|(file, other)| file.path == path && other == problem)
        };
        if is_it(was) {
            return Some(was);
        }
        let file = &self.files[self.file_index(path).ok()?];
        let index = file.problems.iter().position(|other| other == problem)?;
        Some(file.first + index)
    }

    pub fn first_from(&self, path: &Path, at: TextPlace) -> Option<usize> {
        let next = self.how_many_before(path, at);
        (self.count.all > 0).then(|| next % self.count.all)
    }

    pub fn last_before(&self, path: &Path, at: TextPlace) -> Option<usize> {
        let before = self.how_many_before(path, at);
        before.checked_sub(1).or(self.count.all.checked_sub(1))
    }

    fn how_many_before(&self, path: &Path, at: TextPlace) -> usize {
        match self.file_index(path) {
            Ok(index) => {
                let file = &self.files[index];
                file.first + file.problems.partition_point(|problem| problem.start < at)
            }
            Err(next) => self
                .files
                .get(next)
                .map_or(self.count.all, |file| file.first),
        }
    }

    fn file_index(&self, path: &Path) -> Result<usize, usize> {
        self.files
            .binary_search_by(|file| file.path.as_path().cmp(path))
    }

    fn last_file_where(&self, is_it: impl Fn((usize, &FileProblems)) -> bool) -> Option<usize> {
        let (mut from, mut to) = (0, self.files.len());
        while from < to {
            let middle = from.midpoint(to);
            if is_it((middle, &self.files[middle])) {
                from = middle + 1;
            } else {
                to = middle;
            }
        }
        from.checked_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: u32) -> TextPlace {
        TextPlace { line, column: 0 }
    }

    fn problem(line: u32, severity: Severity) -> Problem {
        Problem {
            start: at(line),
            end: at(line),
            severity,
            message: "This is a problem.".to_string(),
            code: None,
        }
    }

    fn rows(files: &[(&str, &[u32])]) -> ProblemRows {
        let known = files.iter().map(|(path, lines)| {
            let problems = lines.iter().map(|line| problem(*line, Severity::Warning));
            (PathBuf::from(path), None, problems.collect())
        });
        ProblemRows::new(known)
    }

    fn two_files() -> ProblemRows {
        rows(&[("/a.rs", &[1, 4]), ("/c.rs", &[0, 7, 9])])
    }

    #[test]
    fn each_file_is_above_its_problems() {
        let rows = two_files();
        let shown: Vec<String> = (0..rows.len())
            .map(|row| match rows.row(row).unwrap() {
                Row::File(file) => file.shown_path.to_string(),
                Row::Problem {
                    number, problem, ..
                } => {
                    assert_eq!(rows.row_of(number), row);
                    format!("{number} on {}", problem.start.line)
                }
            })
            .collect();
        let expected = [
            "/a.rs", "0 on 1", "1 on 4", "/c.rs", "2 on 0", "3 on 7", "4 on 9",
        ];
        assert_eq!(shown, expected);
        assert!(rows.row(rows.len()).is_none());
    }

    #[test]
    fn the_next_one_goes_through_the_files_and_starts_again() {
        let rows = two_files();
        let next = |path: &str, line| rows.first_from(Path::new(path), at(line));
        assert_eq!(next("/a.rs", 0), Some(0));
        assert_eq!(next("/a.rs", 4), Some(1));
        assert_eq!(next("/a.rs", 5), Some(2));
        assert_eq!(next("/b.rs", 0), Some(2));
        assert_eq!(next("/c.rs", 10), Some(0));
        assert_eq!(next("/d.rs", 0), Some(0));
    }

    #[test]
    fn the_one_before_goes_through_the_files_and_starts_again() {
        let rows = two_files();
        let before = |path: &str, line| rows.last_before(Path::new(path), at(line));
        assert_eq!(before("/c.rs", 7), Some(2));
        assert_eq!(before("/c.rs", 0), Some(1));
        assert_eq!(before("/b.rs", 0), Some(1));
        assert_eq!(before("/a.rs", 1), Some(4));
        assert_eq!(before("/d.rs", 0), Some(4));
    }

    #[test]
    fn with_no_problems_there_is_no_next_one() {
        let rows = rows(&[]);
        assert_eq!(rows.first_from(Path::new("/a.rs"), at(0)), None);
        assert_eq!(rows.last_before(Path::new("/a.rs"), at(0)), None);
        assert_eq!(rows.count(), ProblemCount::default());
    }

    #[test]
    fn a_problem_is_found_again_after_the_rows_change() {
        let rows = two_files();
        let find = |line, was| {
            let problem = problem(line, Severity::Warning);
            rows.number_of(Path::new("/c.rs"), &problem, was)
        };
        assert_eq!(find(7, 0), Some(3));
        assert_eq!(find(8, 3), None);
    }

    #[test]
    fn two_equal_problems_keep_their_own_numbers() {
        let rows = rows(&[("/a.rs", &[1, 1])]);
        let equal = problem(1, Severity::Warning);
        let find = |was| rows.number_of(Path::new("/a.rs"), &equal, was);
        assert_eq!((find(0), find(1)), (Some(0), Some(1)));
    }

    #[test]
    fn the_count_knows_an_error_in_any_file() {
        let one = |path: &str, severity| {
            let problems: Rc<[Problem]> = [problem(0, severity)].into();
            (PathBuf::from(path), None, problems)
        };
        let count = |severity| {
            let files = [one("/a.rs", severity), one("/b.rs", Severity::Hint)];
            ProblemRows::new(files.into_iter()).count()
        };
        let with = |has_an_error| ProblemCount {
            all: 2,
            has_an_error,
        };
        assert_eq!(count(Severity::Error), with(true));
        assert_eq!(count(Severity::Warning), with(false));
    }
}
