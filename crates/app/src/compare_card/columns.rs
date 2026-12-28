use tako_protocol::task::{Compare, GuessPart, ResultPart};

use crate::labels;

const SHOWN_FILES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Right,
    Surprise,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    NoGuess,
    Wrong,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub mark: Option<Mark>,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub lines: Vec<Line>,
    pub is_a_list: bool,
    pub has_marks: bool,
}

impl Column {
    pub fn shown(&self, shows_every_file: bool) -> &[Line] {
        let hidden = if shows_every_file { 0 } else { self.hidden() };
        &self.lines[..self.lines.len() - hidden]
    }

    pub fn hidden(&self) -> usize {
        self.lines.len().saturating_sub(SHOWN_FILES)
    }

    fn one(text: String, mark: Option<Mark>, tone: Tone) -> Column {
        Column {
            has_marks: mark.is_some(),
            lines: vec![Line { text, mark, tone }],
            is_a_list: false,
        }
    }
}

pub fn your_guess(compare: &Compare) -> Column {
    let is_a_list = has_several_files(compare);
    match compare.guess.as_slice() {
        [] => Column::one(labels::compare::NO_IDEA.to_string(), None, Tone::NoGuess),
        [only] if !is_a_list => Column::one(only.text.clone(), right_mark(only.right), Tone::Plain),
        guess => Column {
            lines: right_first(guess)
                .map(|part| guessed(part, compare.not_checked))
                .collect(),
            is_a_list: true,
            has_marks: !compare.not_checked,
        },
    }
}

pub fn what_the_arm_did(compare: &Compare) -> Column {
    if has_several_files(compare) {
        return Column {
            lines: in_the_order_of_the_guess(compare).map(did).collect(),
            is_a_list: true,
            has_marks: !compare.not_checked,
        };
    }
    match compare.result.as_slice() {
        [only] => Column::one(only.text.clone(), surprise_mark(only.surprise), Tone::Plain),
        parts => {
            let texts: Vec<&str> = parts.iter().map(|part| part.text.as_str()).collect();
            Column::one(texts.join(" + "), None, Tone::Plain)
        }
    }
}

fn has_several_files(compare: &Compare) -> bool {
    let mut results = compare.result.iter().map(|part| part.text.as_str());
    compare.guess.len() > 1 || (compare.result.len() > 1 && results.all(is_a_path))
}

fn is_a_path(text: &str) -> bool {
    text.contains('/') && !text.contains(char::is_whitespace)
}

fn right_first(guess: &[GuessPart]) -> impl Iterator<Item = &GuessPart> {
    let right = guess.iter().filter(|part| part.right);
    right.chain(guess.iter().filter(|part| !part.right))
}

fn in_the_order_of_the_guess(compare: &Compare) -> impl Iterator<Item = &ResultPart> {
    let place = |part: &ResultPart| {
        right_first(&compare.guess)
            .position(|guess| guess.text == part.text)
            .unwrap_or(usize::MAX)
    };
    let mut expected: Vec<&ResultPart> = compare
        .result
        .iter()
        .filter(|part| !part.surprise)
        .collect();
    expected.sort_by_key(|part| place(part));
    let surprises = compare.result.iter().filter(|part| part.surprise);
    expected.into_iter().chain(surprises)
}

fn guessed(part: &GuessPart, not_checked: bool) -> Line {
    let is_wrong = !part.right && !not_checked;
    Line {
        text: part.text.clone(),
        mark: right_mark(part.right),
        tone: if is_wrong { Tone::Wrong } else { Tone::Plain },
    }
}

fn did(part: &ResultPart) -> Line {
    Line {
        text: part.text.clone(),
        mark: surprise_mark(part.surprise),
        tone: Tone::Plain,
    }
}

fn right_mark(is_right: bool) -> Option<Mark> {
    is_right.then_some(Mark::Right)
}

fn surprise_mark(is_a_surprise: bool) -> Option<Mark> {
    is_a_surprise.then_some(Mark::Surprise)
}

#[cfg(test)]
mod tests {
    use tako_testkit::sample_task;

    use super::*;

    fn compare(guess: &[(&str, bool)], result: &[(&str, bool)]) -> Compare {
        let mut compare = sample_task("compare-open").compares.remove(0);
        compare.guess = guess
            .iter()
            .map(|(text, right)| GuessPart {
                text: text.to_string(),
                right: *right,
            })
            .collect();
        compare.result = result
            .iter()
            .map(|(text, surprise)| ResultPart {
                text: text.to_string(),
                surprise: *surprise,
            })
            .collect();
        compare
    }

    fn shown(column: &Column) -> Vec<(&str, Option<Mark>)> {
        column
            .lines
            .iter()
            .map(|line| (line.text.as_str(), line.mark))
            .collect()
    }

    #[test]
    fn parts_that_arent_files_are_one_line() {
        let close = sample_task("compare-open").compares.remove(0);
        let guess = your_guess(&close);
        assert_eq!(shown(&guess), [("Only in push()", Some(Mark::Right))]);
        let result = what_the_arm_did(&close);
        assert_eq!(shown(&result), [("push() + a key per batch", None)]);
        assert!(!guess.is_a_list && !result.is_a_list);
    }

    #[test]
    fn a_guess_nobody_checked_isnt_wrong() {
        let mut unchecked = compare(
            &[("Only in push()", false)],
            &[("src/a.ts", false), ("src/b.ts", false)],
        );
        unchecked.not_checked = true;
        let guess = your_guess(&unchecked);
        assert_eq!(guess.lines[0].tone, Tone::Plain);
        assert!(!guess.has_marks && !what_the_arm_did(&unchecked).has_marks);
    }

    #[test]
    fn a_guess_with_nothing_right_has_no_mark() {
        let wrong = compare(
            &[("In the queue worker", false)],
            &[("Only in push()", true)],
        );
        assert_eq!(shown(&your_guess(&wrong)), [("In the queue worker", None)]);
        assert_eq!(your_guess(&wrong).lines[0].tone, Tone::Plain);
        assert_eq!(
            shown(&what_the_arm_did(&wrong)),
            [("Only in push()", Some(Mark::Surprise))]
        );
    }

    #[test]
    fn a_gap_says_you_dont_know() {
        let gap = compare(&[], &[("push()", false), ("a key per batch", true)]);
        assert_eq!(your_guess(&gap).lines[0].tone, Tone::NoGuess);
        assert_eq!(shown(&your_guess(&gap)), [("“I don't know”", None)]);
        assert_eq!(
            shown(&what_the_arm_did(&gap)),
            [("push() + a key per batch", None)]
        );
    }

    #[test]
    fn files_you_got_right_come_first_in_both_columns() {
        let files = compare(
            &[
                ("lib/net.ts", false),
                ("src/client.ts", true),
                ("src/banner.tsx", true),
            ],
            &[
                ("routes/sync.ts", true),
                ("src/banner.tsx", false),
                ("src/client.ts", false),
            ],
        );
        let guess = your_guess(&files);
        assert_eq!(
            shown(&guess),
            [
                ("src/client.ts", Some(Mark::Right)),
                ("src/banner.tsx", Some(Mark::Right)),
                ("lib/net.ts", None),
            ]
        );
        assert_eq!(guess.lines[2].tone, Tone::Wrong);
        assert_eq!(
            shown(&what_the_arm_did(&files)),
            [
                ("src/client.ts", None),
                ("src/banner.tsx", None),
                ("routes/sync.ts", Some(Mark::Surprise)),
            ]
        );
    }

    #[test]
    fn one_guessed_file_and_several_changed_ones_are_lists() {
        let files = compare(
            &[("src/client.ts", true)],
            &[("src/client.ts", false), ("src/key.ts", true)],
        );
        assert!(your_guess(&files).is_a_list);
        assert!(what_the_arm_did(&files).is_a_list);
    }

    #[test]
    fn a_list_shows_five_files_until_you_ask_for_more() {
        let names: Vec<String> = (0..8).map(|index| format!("src/{index}.ts")).collect();
        let result: Vec<(&str, bool)> = names.iter().map(|name| (name.as_str(), true)).collect();
        let column = what_the_arm_did(&compare(&[("src/a.ts", false)], &result));
        assert_eq!(column.shown(false).len(), 5);
        assert_eq!(column.hidden(), 3);
        assert_eq!(column.shown(true).len(), 8);
    }
}
