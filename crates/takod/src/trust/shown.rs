use tako_protocol::trust::{DiffLine, DiffRun, LineChange, TrustChange, TrustItem};

pub const MAX_LINE_CHARS: usize = 500;
pub const FOLDED_LINES: usize = 10;
pub const MAX_FOLDED_BYTES: usize = 2 * 1024 * 1024;
const FIRST_CONTROL_PICTURE: u32 = 0x2400;
const DELETE: char = '\u{7f}';
const DELETE_PICTURE: char = '\u{2421}';

pub fn lines(text: &str) -> Vec<String> {
    text.lines().flat_map(broken).collect()
}

pub fn diff_lines(lines: Vec<DiffLine>) -> Vec<DiffLine> {
    lines
        .into_iter()
        .flat_map(|line| {
            broken(&line.text).into_iter().map(move |text| DiffLine {
                change: line.change,
                text,
            })
        })
        .collect()
}

pub fn runs(lines: Vec<DiffLine>) -> Vec<DiffRun> {
    let mut runs: Vec<DiffRun> = Vec::new();
    for line in lines {
        match runs.last_mut() {
            Some(run) if run.change == line.change => {
                run.text.push('\n');
                run.text.push_str(&line.text);
            }
            _ => runs.push(DiffRun {
                change: line.change,
                text: line.text,
            }),
        }
    }
    runs
}

pub fn unchanged_run(lines: &[String]) -> Vec<DiffRun> {
    if lines.is_empty() {
        return Vec::new();
    }
    vec![DiffRun {
        change: LineChange::Same,
        text: lines.join("\n"),
    }]
}

pub struct FirstLines {
    bytes_left: usize,
}

impl Default for FirstLines {
    fn default() -> FirstLines {
        FirstLines {
            bytes_left: MAX_FOLDED_BYTES,
        }
    }
}

impl FirstLines {
    pub fn item(&mut self, mut item: TrustItem) -> TrustItem {
        let kept = self.fits(item.lines.iter().map(String::len));
        item.lines.truncate(kept);
        item
    }

    pub fn change(&mut self, mut change: TrustChange) -> TrustChange {
        let kept = self.fits(change.lines.iter().map(|line| line.text.len()));
        change.lines.truncate(kept);
        change
    }

    fn fits(&mut self, lengths: impl Iterator<Item = usize>) -> usize {
        let mut kept = 0;
        for length in lengths.take(FOLDED_LINES) {
            let Some(left) = self.bytes_left.checked_sub(length) else {
                break;
            };
            self.bytes_left = left;
            kept += 1;
        }
        kept
    }
}

pub fn visible(line: &str) -> String {
    let mut shown = String::new();
    for char in line.chars() {
        push_visible(&mut shown, char);
    }
    shown
}

fn broken(line: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    let mut length = 0;
    for char in line.chars() {
        if length == MAX_LINE_CHARS {
            pieces.push(std::mem::take(&mut piece));
            length = 0;
        }
        push_visible(&mut piece, char);
        length += 1;
    }
    pieces.push(piece);
    pieces
}

fn push_visible(piece: &mut String, char: char) {
    if char == '\t' {
        piece.push(char);
    } else if char == DELETE {
        piece.push(DELETE_PICTURE);
    } else if char.is_ascii_control() {
        piece.extend(char::from_u32(FIRST_CONTROL_PICTURE + u32::from(char)));
    } else if char.is_control() || is_hidden(char) {
        piece.push_str(&format!("<U+{:04X}>", u32::from(char)));
    } else {
        piece.push(char);
    }
}

fn is_hidden(char: char) -> bool {
    matches!(
        char,
        '\u{ad}'
            | '\u{61c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn same(text: &str) -> DiffLine {
        DiffLine {
            change: LineChange::Same,
            text: text.to_string(),
        }
    }

    fn item(lines: usize, length: usize) -> TrustItem {
        TrustItem {
            path: PathBuf::from(".claude/hooks/format.sh"),
            hash: "9ab2".to_string(),
            lines: vec!["a".repeat(length); lines],
            line_count: lines as u32,
            warnings: Vec::new(),
            agents: Vec::new(),
        }
    }

    #[test]
    fn a_long_line_goes_on_in_the_next_one() {
        let text = "a".repeat(MAX_LINE_CHARS) + "b\nc";
        assert_eq!(
            lines(&text),
            ["a".repeat(MAX_LINE_CHARS).as_str(), "b", "c"]
        );
    }

    #[test]
    fn an_empty_line_stays_a_line() {
        assert_eq!(lines("a\n\nb\n"), ["a", "", "b"]);
    }

    #[test]
    fn shows_characters_that_have_no_look_of_their_own() {
        assert_eq!(
            lines("a\u{1b}[2K\u{202e}b\u{200b}c\td"),
            ["a\u{241b}[2K<U+202E>b<U+200B>c\td"]
        );
    }

    #[test]
    fn runs_join_lines_of_the_same_kind_and_split_back() {
        let added = DiffLine {
            change: LineChange::Added,
            text: "c".to_string(),
        };
        let all = vec![same("a"), same(""), added, same("d")];
        let runs = runs(all.clone());
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].text, "a\n");
        let split: Vec<DiffLine> = runs.iter().flat_map(DiffRun::lines).collect();
        assert_eq!(split, all);
    }

    #[test]
    fn a_folded_file_keeps_its_first_ten_lines_and_its_line_count() {
        let folded = FirstLines::default().item(item(412, 5));
        assert_eq!(folded.lines.len(), FOLDED_LINES);
        assert_eq!(folded.line_count, 412);
    }

    #[test]
    fn many_files_with_long_lines_fold_to_no_lines_when_the_answer_gets_too_long() {
        let mut first_lines = FirstLines { bytes_left: 25 };
        assert_eq!(first_lines.item(item(3, 10)).lines.len(), 2);
        assert_eq!(first_lines.item(item(3, 10)).lines.len(), 0);
    }
}
