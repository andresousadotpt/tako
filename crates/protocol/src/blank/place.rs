use std::ops::RangeInclusive;

use super::Blank;

const CLOSERS: [char; 3] = ['}', ')', ']'];
const OPENERS: [char; 4] = ['{', '(', '[', ':'];
const LAST_WORD: &str = "end";

pub fn lines_of_your_part<'a>(
    blank: &Blank,
    lines: impl Iterator<Item = (usize, &'a str)> + Clone,
) -> Option<RangeInclusive<usize>> {
    let wanted = blank.line as usize;
    let has_the_name = |(_, text): &(usize, &str)| text.contains(blank.identifier());
    let (first, head) = lines
        .clone()
        .filter(has_the_name)
        .min_by_key(|(number, _)| number.abs_diff(wanted))?;
    let below = lines.skip_while(|(number, _)| *number <= first);
    Some(first..=last_line(first, head, below))
}

fn last_line<'a>(first: usize, head: &str, below: impl Iterator<Item = (usize, &'a str)>) -> usize {
    let mut last = first;
    for ((number, text), expected) in below.zip(first + 1..) {
        if number != expected {
            break;
        }
        if text.trim().is_empty() {
            continue;
        }
        let is_deeper = indent(text) > indent(head);
        if !is_deeper && !(indent(text) == indent(head) && goes_on(text)) {
            break;
        }
        last = number;
        if !is_deeper && !text.trim_end().ends_with(OPENERS) {
            break;
        }
    }
    last
}

fn indent(text: &str) -> usize {
    text.len() - text.trim_start().len()
}

fn goes_on(text: &str) -> bool {
    let text = text.trim();
    text == LAST_WORD || text == "{" || text.starts_with(CLOSERS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arm::ArmId;
    use crate::blank::BlankState;
    use crate::storage::RepoId;
    use crate::task::Author;

    fn blank(name: &str, line: u32) -> Blank {
        Blank {
            by: Author {
                name: "Writer".to_string(),
                arm: ArmId("writer-1".to_string()),
            },
            repo: RepoId("github.com/example/sync-service".to_string()),
            path: "src/sync/client.ts".to_string(),
            line,
            name: name.to_string(),
            decide: "When does the client stop trying?".to_string(),
            only_line: None,
            state: BlankState::Open,
            versions: None,
        }
    }

    fn part_in(code: &str, line: u32, name: &str) -> Option<RangeInclusive<usize>> {
        let blank = blank(name, line);
        let lines = code.lines().enumerate();
        lines_of_your_part(&blank, lines.map(|(at, text)| (at + 1, text)))
    }

    #[test]
    fn a_part_ends_where_its_function_ends() {
        let rust = "fn a() {\n}\n\n    fn b(&self) -> u32 {\n\n        2\n    }\n\n    fn c() {}\n";
        assert_eq!(part_in(rust, 4, "b(&self)"), Some(4..=7));
        assert_eq!(part_in(rust, 9, "c()"), Some(9..=9));
        let python = "def stops(\n    tries,\n):\n    return tries > 5\n\ndef other():\n    pass\n";
        assert_eq!(part_in(python, 1, "stops(tries)"), Some(1..=4));
        let ruby = "def stops\n  true\nend\nputs 1\n";
        assert_eq!(part_in(ruby, 1, "stops"), Some(1..=3));
        let c = "bool stops(int n)\n{\n  return n;\n}\nint x;\n";
        assert_eq!(part_in(c, 1, "stops(int n)"), Some(1..=4));
    }

    #[test]
    fn a_part_that_moved_is_found_by_its_name() {
        let code = "// a\n// b\n// c\nfunction giveUp() {\n  return true\n}\n";
        assert_eq!(part_in(code, 2, "giveUp()"), Some(4..=6));
        assert_eq!(part_in(code, 2, "stop()"), None);
    }

    #[test]
    fn a_gap_between_the_lines_ends_the_part() {
        let lines = [(4, "fn giveUp() {"), (5, "  1"), (9, "  2")];
        let blank = blank("giveUp()", 4);
        let part = lines_of_your_part(&blank, lines.into_iter());
        assert_eq!(part, Some(4..=5));
    }
}
