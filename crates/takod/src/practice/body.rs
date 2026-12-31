use std::ops::Range;

use tako_protocol::practice::PracticeOpenDrillResult;

use super::check::GAP;
use super::source_lines::{SourceLines, hash_of};

pub const MOST_LINES: usize = 15;
const MOST_LINES_AROUND: usize = 400;
const LONGEST_TEXT: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    lines: Range<usize>,
    pub says: String,
}

struct Blank<'a> {
    above: Vec<&'a str>,
    below: Vec<&'a str>,
}

impl Body {
    pub fn in_source(code: &str, source: &str) -> Option<Body> {
        let blank = Blank::in_code(code)?;
        let own: Vec<&str> = source.lines().collect();
        let with_text = lines_with_text(&own);
        let first_below = with_text.len().checked_sub(blank.below.len())?;
        let (above, below) = (
            with_text.get(..blank.above.len())?,
            &with_text[first_below..],
        );
        let is_the_same =
            |own: &[(usize, &str)], shown: &[&str]| own.iter().map(|(_, line)| line).eq(shown);
        if !is_the_same(above, &blank.above) || !is_the_same(below, &blank.below) {
            return None;
        }
        let from = above.last()?.0 + 1;
        let to = below.first().map_or(own.len(), |(at, _)| *at);
        let says = own.get(from..to)?.join("\n");
        (!says.trim().is_empty()).then_some(Body {
            lines: from..to,
            says,
        })
    }

    pub fn in_file(code: &str, source: &SourceLines, file: &str) -> Option<Body> {
        let text = source.lines.in_text(file)?;
        if hash_of(&text) != source.hash {
            return None;
        }
        let body = Body::in_source(code, &text)?;
        let above = source.lines.from - 1;
        Some(Body {
            lines: body.lines.start + above..body.lines.end + above,
            says: body.says,
        })
    }

    pub fn is_the_same_as(&self, text: &str) -> bool {
        without_the_indent(&self.says) == without_the_indent(text)
    }

    pub fn fill(&self, file: &str, text: &str) -> Option<String> {
        let is_plain = |letter: char| !letter.is_control() || matches!(letter, '\n' | '\t');
        if text.len() > LONGEST_TEXT || !text.chars().all(is_plain) {
            return None;
        }
        let lines: Vec<&str> = file.split_inclusive('\n').collect();
        let old = lines.get(self.lines.clone())?;
        let last = *old.last()?;
        let new_line = if file.contains("\r\n") { "\r\n" } else { "\n" };
        let end = &last[last.trim_end_matches(['\r', '\n']).len()..];
        let yours = text.lines().collect::<Vec<&str>>().join(new_line);
        let above = lines[..self.lines.start].concat();
        let below = lines[self.lines.end..].concat();
        Some(format!("{above}{yours}{end}{below}"))
    }

    pub fn around(&self, file: &str) -> PracticeOpenDrillResult {
        let lines: Vec<&str> = file.lines().collect();
        let from = self.lines.start.saturating_sub(MOST_LINES_AROUND);
        let to = lines.len().min(self.lines.end + MOST_LINES_AROUND);
        let first = self.says.lines().find(|line| !line.trim().is_empty());
        PracticeOpenDrillResult {
            above: owned(&lines[from..self.lines.start]),
            below: owned(&lines[self.lines.end..to]),
            first_line: from + 1,
            indent: indent_of(first.unwrap_or_default()).to_string(),
            comes_back_late: None,
        }
    }
}

pub fn around_the_blank(code: &str, source: &SourceLines) -> Option<PracticeOpenDrillResult> {
    let at = code.lines().position(is_the_blank)?;
    let lines: Vec<&str> = code.lines().collect();
    Some(PracticeOpenDrillResult {
        above: owned(&lines[..at]),
        below: owned(&lines[at + 1..]),
        first_line: source.lines.from,
        indent: indent_of(lines[at]).to_string(),
        comes_back_late: None,
    })
}

impl<'a> Blank<'a> {
    fn in_code(code: &'a str) -> Option<Blank<'a>> {
        let lines: Vec<&str> = code.lines().collect();
        let at = lines.iter().position(|line| is_the_blank(line))?;
        let above = texts(&lines[..at]);
        let is_a_body = code.matches(GAP).count() == 1 && !above.is_empty();
        is_a_body.then(|| Blank {
            above,
            below: texts(&lines[at + 1..]),
        })
    }
}

fn is_the_blank(line: &str) -> bool {
    line.trim() == GAP
}

fn texts<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let texts = lines_with_text(lines).into_iter();
    texts.map(|(_, line)| line).collect()
}

fn lines_with_text<'a>(lines: &[&'a str]) -> Vec<(usize, &'a str)> {
    let lines = lines.iter().map(|line| line.trim()).enumerate();
    lines.filter(|(_, line)| !line.is_empty()).collect()
}

fn without_the_indent(text: &str) -> Vec<&str> {
    let lines = text.lines().map(str::trim_end);
    let lines: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
    let indents = lines.iter().map(|line| indent_of(line).len());
    let shared = indents.min().unwrap_or_default();
    lines.into_iter().map(|line| &line[shared..]).collect()
}

fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

fn owned(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "import x\n\nfunction backoff(i) {\n  const wait = 200 * 2 ** i\n\n  return min(wait, MOST)\n}\nlog()\n";
    const CODE: &str = "function backoff(i) {\n  ____\n}";
    const SAYS: &str = "  const wait = 200 * 2 ** i\n\n  return min(wait, MOST)";

    fn source(lines: &str, file: &str) -> SourceLines {
        let lines = lines.parse().unwrap();
        let text = super::super::source_lines::Lines::in_text(lines, file).unwrap();
        SourceLines::new("net.ts", lines, &text)
    }

    fn body() -> Body {
        Body::in_file(CODE, &source("3-7", FILE), FILE).unwrap()
    }

    #[test]
    fn your_text_goes_only_where_the_body_is() {
        assert_eq!(body().says, SAYS);
        let filled = body().fill(FILE, "  a()\n\tb()\n").unwrap();
        assert_eq!(filled, FILE.replace(SAYS, "  a()\n\tb()"));
    }

    #[test]
    fn the_file_keeps_its_line_ends() {
        let file = FILE.replace('\n', "\r\n");
        let body = Body::in_file(CODE, &source("3-7", &file), &file).unwrap();
        let filled = body.fill(&file, "  a()\n  b()").unwrap();
        assert_eq!(
            filled,
            file.replace(&SAYS.replace('\n', "\r\n"), "  a()\r\n  b()")
        );
    }

    #[test]
    fn a_body_at_the_end_of_the_file_has_nothing_below() {
        let file = "def wait(i):\n    return 2 ** i";
        let body = Body::in_file("def wait(i):\n    ____", &source("1-2", file), file).unwrap();
        assert_eq!(
            body.fill(file, "    return 1").unwrap(),
            "def wait(i):\n    return 1"
        );
        assert_eq!(body.around(file).below, Vec::<String>::new());
    }

    #[test]
    fn a_text_with_control_characters_or_no_end_goes_nowhere() {
        assert_eq!(body().fill(FILE, "a()\u{1b}[2J"), None);
        assert_eq!(body().fill(FILE, "a()\r"), None);
        assert_eq!(body().fill(FILE, &"a".repeat(LONGEST_TEXT + 1)), None);
    }

    #[test]
    fn code_that_differs_from_the_source_has_no_body() {
        for code in [
            "function backoff(i, j) {\n  ____\n}",
            "function backoff(i) {\n  steal()\n  ____\n}",
            "function backoff(i) {\n  ____\n  steal()\n}",
            "function backoff(i) {\n  return ____\n}",
            "function backoff(i) {\n  ____\n  ____\n}",
            "function backoff(i) {\n  ____",
            "function backoff(i) {\n}",
            "____\n}",
        ] {
            let found = Body::in_file(code, &source("3-7", FILE), FILE);
            let is_only_shorter = code.ends_with("____") && found.is_some();
            assert!(found.is_none() || is_only_shorter, "{code}");
        }
    }

    #[test]
    fn a_function_with_no_body_has_none() {
        assert_eq!(Body::in_source(CODE, "function backoff(i) {\n\n}"), None);
        assert_eq!(Body::in_source("a {\n  ____\n}\n}", "a {\n}"), None);
    }

    #[test]
    fn a_file_that_differs_from_the_source_has_no_body() {
        let changed = FILE.replace("200", "100");
        assert_eq!(Body::in_file(CODE, &source("3-7", FILE), &changed), None);
        let mut other = source("3-7", FILE);
        other.lines = "2-6".parse().unwrap();
        assert_eq!(Body::in_file(CODE, &other, FILE), None);
    }

    #[test]
    fn the_indent_around_the_body_and_blank_lines_dont_matter() {
        let same = "const wait = 200 * 2 ** i\nreturn min(wait, MOST)  \n";
        assert!(body().is_the_same_as(same));
        assert!(!body().is_the_same_as("const wait = 200 * 2 ** i\n  return min(wait, MOST)"));
        assert!(!body().is_the_same_as("const wait = 200*2 ** i\nreturn min(wait, MOST)"));
    }

    #[test]
    fn the_editor_gets_what_is_around_the_body_and_never_the_body() {
        let around = body().around(FILE);
        assert_eq!(around.above, ["import x", "", "function backoff(i) {"]);
        assert_eq!(around.below, ["}", "log()"]);
        assert_eq!((around.first_line, around.indent.as_str()), (1, "  "));
        let around = around_the_blank(CODE, &source("3-7", FILE)).unwrap();
        assert_eq!(around.above, ["function backoff(i) {"]);
        assert_eq!(around.below, ["}"]);
        assert_eq!((around.first_line, around.indent.as_str()), (3, "  "));
    }

    #[test]
    fn a_long_file_shows_the_lines_near_the_body() {
        let file = format!("{}{FILE}", "x()\n".repeat(1000));
        let body = Body::in_file(CODE, &source("1003-1007", &file), &file).unwrap();
        let around = body.around(&file);
        assert_eq!(around.above.len(), MOST_LINES_AROUND);
        assert_eq!(around.first_line, 1003 + 1 - MOST_LINES_AROUND);
    }
}
