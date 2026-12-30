use super::check::GAP;
use super::source_lines::{SourceLines, hash_of};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
    line: usize,
    before: String,
    after: String,
    pub says: String,
}

impl Gap {
    pub fn find(code: &str, source: &SourceLines, file: &str) -> Option<Gap> {
        let source_text = source.lines.in_text(file)?;
        if hash_of(&source_text) != source.hash {
            return None;
        }
        let shown = lines_with_text(code);
        let gap = shown.iter().position(|(_, line)| line.contains(GAP))?;
        let (before, after) = shown[gap].1.split_once(GAP)?;
        if after.contains(GAP) || shown[gap + 1..].iter().any(|(_, line)| line.contains(GAP)) {
            return None;
        }
        let own = lines_with_text(&source_text);
        let is_here = |lines: &&[(usize, &str)]| {
            lines
                .iter()
                .zip(&shown)
                .enumerate()
                .all(|(at, ((_, own), (_, shown)))| at == gap || own == shown)
                && says(lines[gap].1, before, after).is_some()
        };
        let mut places = own.windows(shown.len()).filter(is_here);
        let place = places.next()?;
        if places.next().is_some() {
            return None;
        }
        let (line, text) = place[gap];
        Some(Gap {
            line: source.lines.from - 1 + line,
            before: before.to_string(),
            after: after.to_string(),
            says: says(text, before, after)?.trim().to_string(),
        })
    }

    pub fn fill(&self, file: &str, text: &str) -> Option<String> {
        if text.chars().any(char::is_control) {
            return None;
        }
        let mut lines: Vec<String> = file.split_inclusive('\n').map(str::to_string).collect();
        let old = lines.get_mut(self.line)?;
        let indent = &old[..old.len() - old.trim_start().len()];
        let end = &old[old.trim_end().len()..];
        *old = format!("{indent}{}{text}{}{end}", self.before, self.after);
        Some(lines.concat())
    }
}

fn says<'a>(line: &'a str, before: &str, after: &str) -> Option<&'a str> {
    let says = line.strip_prefix(before)?.strip_suffix(after)?;
    (!says.trim().is_empty()).then_some(says)
}

fn lines_with_text(text: &str) -> Vec<(usize, &str)> {
    let lines = text.lines().map(str::trim).enumerate();
    lines.filter(|(_, line)| !line.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "import x\n\nfunction backoff(i) {\r\n  return 200 * 2 ** i;\r\n}\nlog()\n";
    const CODE: &str = "function backoff(i) {\n  return 200 * ____;\n}";

    fn source(lines: &str) -> SourceLines {
        let lines = lines.parse().unwrap();
        let text = super::super::source_lines::Lines::in_text(lines, FILE).unwrap();
        SourceLines::new("net.ts", lines, &text)
    }

    #[test]
    fn your_text_goes_only_where_the_gap_is() {
        let gap = Gap::find(CODE, &source("3-5"), FILE).unwrap();
        assert_eq!(gap.says, "2 ** i");
        let expected = FILE.replace("2 ** i", "(1 << i)");
        assert_eq!(gap.fill(FILE, "(1 << i)").unwrap(), expected);
        assert_eq!(gap.fill(FILE, "1;\nsteal()"), None);
    }

    #[test]
    fn code_that_differs_from_the_source_has_no_gap() {
        for code in [
            "function backoff(i, j) {\n  return 200 * ____;\n}",
            "function backoff(i) {\n  steal()\n  return 200 * ____;\n}",
            "function backoff(i) {\n  return 100 * ____;\n}",
            "function backoff(i) {\n  return ____ * ____;\n}",
            "function backoff(i) {\n  return 200;\n}",
            "function backoff(i) {\n}\n____",
        ] {
            assert_eq!(Gap::find(code, &source("3-5"), FILE), None, "{code}");
        }
    }

    #[test]
    fn other_lines_in_the_file_than_the_item_was_made_from_have_no_gap() {
        let mut other = source("3-5");
        other.lines = "2-4".parse().unwrap();
        assert_eq!(Gap::find(CODE, &other, FILE), None);
    }

    #[test]
    fn a_gap_that_fits_in_two_places_has_none() {
        let file = "save(1)\nsave(2)\n";
        let lines = "1-2".parse().unwrap();
        let source = SourceLines::new("net.ts", lines, file.trim_end());
        assert_eq!(Gap::find("save(____)", &source, file), None);
    }
}
