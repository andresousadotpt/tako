use std::fmt::Write;
use std::ops::Range;

use imara_diff::{Algorithm, Diff, InternedInput};

const NO_LINE_BREAK: &str = "\n\\ No newline at end of file\n";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Edit {
    old_bytes: Range<usize>,
    new_bytes: Range<usize>,
    old_lines: Range<usize>,
    new_lines: Range<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiskEdits {
    edits: Vec<Edit>,
}

impl DiskEdits {
    pub fn between(old: &str, new: &str) -> DiskEdits {
        let input = InternedInput::new(old, new);
        let mut diff = Diff::compute(Algorithm::Histogram, &input);
        diff.postprocess_lines(&input);
        let (old_starts, new_starts) = (line_starts(old), line_starts(new));
        let lines = |lines: Range<u32>| lines.start as usize..lines.end as usize;
        let bytes = |starts: &[usize], lines: &Range<usize>| starts[lines.start]..starts[lines.end];
        let edits = diff
            .hunks()
            .map(|hunk| {
                let (old_lines, new_lines) = (lines(hunk.before), lines(hunk.after));
                Edit {
                    old_bytes: bytes(&old_starts, &old_lines),
                    new_bytes: bytes(&new_starts, &new_lines),
                    old_lines,
                    new_lines,
                }
            })
            .collect();
        DiskEdits { edits }
    }

    pub fn as_one_edit(&self) -> Option<(Range<usize>, Range<usize>)> {
        let (first, last) = (self.edits.first()?, self.edits.last()?);
        Some((
            first.old_bytes.start..last.old_bytes.end,
            first.new_bytes.start..last.new_bytes.end,
        ))
    }

    pub fn moved_offset(&self, offset: usize) -> usize {
        let places = self
            .edits
            .iter()
            .map(|edit| (&edit.old_bytes, &edit.new_bytes));
        moved(offset, places)
    }

    pub fn moved_line(&self, line: usize) -> usize {
        let places = self
            .edits
            .iter()
            .map(|edit| (&edit.old_lines, &edit.new_lines));
        moved(line, places)
    }

    pub fn new_lines(&self) -> impl Iterator<Item = Range<usize>> {
        self.edits.iter().map(|edit| edit.new_lines.clone())
    }

    pub fn old_lines(&self) -> impl Iterator<Item = Range<usize>> {
        self.edits.iter().map(|edit| edit.old_lines.clone())
    }

    pub fn lines_that_differ(&self) -> usize {
        self.edits
            .iter()
            .map(|edit| edit.old_lines.len().max(edit.new_lines.len()))
            .sum()
    }

    pub fn hunks(&self, old: &str, new: &str, context: usize) -> String {
        let old: Vec<&str> = old.split_inclusive('\n').collect();
        let new: Vec<&str> = new.split_inclusive('\n').collect();
        let mut hunks = String::new();
        let near = |pair: &[Edit]| pair[1].old_lines.start - pair[0].old_lines.end <= context * 2;
        let mut rest = self.edits.as_slice();
        while !rest.is_empty() {
            let joined = rest.windows(2).take_while(|pair| near(pair)).count() + 1;
            let (edits, after) = rest.split_at(joined);
            push_hunk(&mut hunks, edits, &old, &new, context);
            rest = after;
        }
        hunks
    }
}

fn push_hunk(hunks: &mut String, edits: &[Edit], old: &[&str], new: &[&str], context: usize) {
    let (first, last) = (&edits[0], &edits[edits.len() - 1]);
    let before = first.old_lines.start.min(context);
    let after = (old.len() - last.old_lines.end).min(context);
    let old_lines = first.old_lines.start - before..last.old_lines.end + after;
    let new_lines = first.new_lines.start - before..last.new_lines.end + after;
    let _ = writeln!(
        hunks,
        "@@ -{} +{} @@",
        numbered(&old_lines),
        numbered(&new_lines)
    );
    let mut next = old_lines.start;
    for edit in edits {
        push_lines(hunks, ' ', &old[next..edit.old_lines.start]);
        push_lines(hunks, '-', &old[edit.old_lines.clone()]);
        push_lines(hunks, '+', &new[edit.new_lines.clone()]);
        next = edit.old_lines.end;
    }
    push_lines(hunks, ' ', &old[next..old_lines.end]);
}

fn push_lines(hunks: &mut String, mark: char, lines: &[&str]) {
    for line in lines {
        hunks.push(mark);
        hunks.push_str(line);
        if !line.ends_with('\n') {
            hunks.push_str(NO_LINE_BREAK);
        }
    }
}

fn numbered(lines: &Range<usize>) -> String {
    let first = lines.start + usize::from(!lines.is_empty());
    format!("{first},{}", lines.len())
}

fn line_starts(text: &str) -> Vec<usize> {
    let ends = text.split_inclusive('\n').scan(0, |end, line| {
        *end += line.len();
        Some(*end)
    });
    [0].into_iter().chain(ends).collect()
}

fn moved<'a>(
    place: usize,
    edits: impl Iterator<Item = (&'a Range<usize>, &'a Range<usize>)>,
) -> usize {
    match edits.take_while(|(old, _)| old.start <= place).last() {
        None => place,
        Some((old, new)) if place >= old.end => new.end + (place - old.end),
        Some((old, new)) => new.start + (place - old.start).min(new.len().saturating_sub(1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % limit
        }

        fn text(&mut self) -> String {
            let lines = ["a\n", "b\n", "é ü\n", "\n", "日本\n"];
            let count = self.below(12);
            let mut text: String = (0..count)
                .map(|_| lines[self.below(lines.len() as u64) as usize])
                .collect();
            if self.below(3) == 0 {
                text.push_str("no last line break");
            }
            text
        }
    }

    #[test]
    fn the_edit_turns_one_text_into_the_other() {
        let mut random = Random(7);
        for _ in 0..2_000 {
            let (old, new) = (random.text(), random.text());
            let edits = DiskEdits::between(&old, &new);
            let mut edited = old.clone();
            if let Some((from, to)) = edits.as_one_edit() {
                edited.replace_range(from, &new[to]);
            }
            assert_eq!(edited, new, "from {old:?}");
            assert_eq!(edits == DiskEdits::default(), old == new);
        }
    }

    #[test]
    fn a_caret_in_a_line_that_stays_keeps_its_place_in_that_line() {
        let mut random = Random(11);
        for _ in 0..2_000 {
            let (old, new) = (random.text(), random.text());
            let edits = DiskEdits::between(&old, &new);
            let starts = line_starts(&old);
            for (line, text) in old.split_inclusive('\n').enumerate() {
                let start = edits.moved_offset(starts[line]);
                assert!(start <= new.len(), "{old:?} to {new:?}");
                if edits.old_lines().any(|changed| changed.contains(&line)) {
                    continue;
                }
                assert!(new[start..].starts_with(text), "{old:?} to {new:?}");
                assert_eq!(edits.moved_offset(starts[line] + text.len() - 1), {
                    start + text.len() - 1
                });
                assert_eq!(line_starts(&new)[edits.moved_line(line)], start);
            }
        }
    }

    #[test]
    fn a_caret_in_a_changed_line_stays_near() {
        let edits = DiskEdits::between("one\ntwo two\nthree\n", "one\n2\nthree\n");
        assert_eq!(edits.moved_offset(4), 4);
        assert_eq!(edits.moved_offset(10), 5);
        assert_eq!(edits.moved_offset(12), 6);
        assert_eq!(edits.lines_that_differ(), 1);
    }

    #[test]
    fn far_changes_get_their_own_hunk() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9";
        let new = "1\ntwo\n3\n4\n5\n6\n7\n8\n9\n";
        let edits = DiskEdits::between(old, new);
        let hunks = "@@ -1,3 +1,3 @@\n 1\n-2\n+two\n 3\n\
            @@ -8,2 +8,2 @@\n 8\n-9\n\\ No newline at end of file\n+9\n";
        assert_eq!(edits.hunks(old, new, 1), hunks);
        assert_eq!(edits.hunks(old, new, 3).matches("@@ -").count(), 1);
        assert_eq!(edits.lines_that_differ(), 2);
    }

    #[test]
    fn a_hunk_with_only_new_lines_starts_at_the_line_before() {
        let edits = DiskEdits::between("", "a\n");
        assert_eq!(edits.hunks("", "a\n", 3), "@@ -0,0 +1,1 @@\n+a\n");
    }
}
