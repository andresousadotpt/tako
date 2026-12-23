use std::ops::Range;

const LONGEST: usize = 300;
const BEFORE_THE_MATCH: usize = 100;
const CUT: &str = "…";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownLine {
    pub text: String,
    kept: Range<usize>,
    added_before: usize,
}

impl ShownLine {
    pub fn around(line: &str, found: &Range<usize>) -> ShownLine {
        let indent = line.len() - line.trim_start().len();
        let first = indent.min(found.start);
        let is_long = line.len() - first > LONGEST;
        let start = if is_long && found.start - first > BEFORE_THE_MATCH {
            line.floor_char_boundary(found.start - BEFORE_THE_MATCH)
        } else {
            first
        };
        let end = line.floor_char_boundary(start + LONGEST);
        let cut_before = if start > first { CUT } else { "" };
        let cut_after = if end < line.len() { CUT } else { "" };
        ShownLine {
            text: format!("{cut_before}{}{cut_after}", &line[start..end]),
            kept: start..end,
            added_before: cut_before.len(),
        }
    }

    pub fn place_of(&self, part: &Range<usize>) -> Range<usize> {
        let place = |column: usize| {
            self.added_before + column.clamp(self.kept.start, self.kept.end) - self.kept.start
        };
        place(part.start)..place(part.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_shows_without_its_indent() {
        let shown = ShownLine::around("    await sleep(1)", &(10..15));
        assert_eq!(shown.text, "await sleep(1)");
        assert_eq!(shown.place_of(&(10..15)), 6..11);
        let at_the_start = ShownLine::around("  a", &(0..0));
        assert_eq!(at_the_start.text, "  a");
        assert_eq!(at_the_start.place_of(&(0..0)), 0..0);
    }

    #[test]
    fn a_long_line_shows_the_part_around_the_match() {
        let line = format!("{}sleep{}", "é".repeat(400), "é".repeat(400));
        let shown = ShownLine::around(&line, &(800..805));
        assert!(shown.text.len() <= LONGEST + 2 * CUT.len());
        assert!(shown.text.starts_with(CUT) && shown.text.ends_with(CUT));
        assert_eq!(&shown.text[shown.place_of(&(800..805))], "sleep");
    }

    #[test]
    fn a_part_that_was_cut_off_is_empty() {
        let line = format!("sleep{}sleep", " ".repeat(LONGEST));
        let shown = ShownLine::around(&line, &(0..5));
        let cut_off = shown.place_of(&(line.len() - 5..line.len()));
        assert!(cut_off.is_empty());
    }
}
