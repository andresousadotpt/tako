use std::collections::VecDeque;

const KEPT: usize = 64 * 1024;
const LAST_LINES: usize = 10;
const LONGEST_LINE: usize = 200;
const ESCAPE: char = '\u{1b}';
const BELL: char = '\u{7}';

#[derive(Debug, Default)]
pub struct Tail {
    bytes: VecDeque<u8>,
    is_cut: bool,
}

impl Tail {
    pub fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend(bytes);
        let extra = self.bytes.len().saturating_sub(KEPT);
        self.is_cut |= extra > 0;
        self.bytes.drain(..extra);
    }

    pub fn last_lines(mut self, secrets: &[String]) -> String {
        let text = String::from_utf8_lossy(self.bytes.make_contiguous()).into_owned();
        let whole = match text.split_once('\n') {
            Some((_, rest)) if self.is_cut => rest,
            _ if self.is_cut => "",
            _ => &text,
        };
        let shown = tako_redact::redact_last_lines(&plain(whole), LAST_LINES, secrets);
        let lines: Vec<String> = shown.lines().map(cut).collect();
        lines.join("\n")
    }
}

fn cut(line: &str) -> String {
    line.trim_end().chars().take(LONGEST_LINE).collect()
}

fn plain(text: &str) -> String {
    let lines: Vec<String> = without_escapes(text).split('\n').map(plain_line).collect();
    lines.join("\n")
}

fn plain_line(line: &str) -> String {
    let line = line.trim_end_matches('\r');
    let last_written = line.rsplit('\r').next().unwrap_or_default();
    let is_shown = |char: &char| *char == '\t' || !char.is_control();
    last_written.chars().filter(is_shown).collect()
}

fn without_escapes(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(char) = rest.next() {
        if char != ESCAPE {
            kept.push(char);
            continue;
        }
        match rest.next_if(|next| *next != '\n') {
            Some('[') => while rest.next_if(|next| (' '..='?').contains(next)).is_some() {},
            Some(']' | 'P' | 'X' | '^' | '_') => {
                skip_a_string(&mut rest);
                continue;
            }
            _ => continue,
        }
        rest.next_if(|next| ('@'..='~').contains(next));
    }
    kept
}

fn skip_a_string(rest: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    while let Some(char) = rest.next_if(|next| *next != '\n') {
        if char == BELL {
            return;
        }
        if char == ESCAPE {
            rest.next_if_eq(&'\\');
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn last_lines(output: &str, secrets: &[&str]) -> String {
        let mut tail = Tail::default();
        tail.push(output.as_bytes());
        let secrets: Vec<String> = secrets.iter().map(ToString::to_string).collect();
        tail.last_lines(&secrets)
    }

    #[test]
    fn only_plain_text_stays() {
        let output = "\u{1b}[31m× doubles\u{1b}[0m\u{1b}[2K\n10%\r50%\r100%\r\n\u{1b}]8;;https://example.com\u{7}a link\u{1b}]8;;\u{1b}\\\nbell\u{7}\u{9b}\n";
        assert_eq!(last_lines(output, &[]), "× doubles\n100%\na link\nbell");
    }

    #[test]
    fn a_secret_goes_also_with_colors_inside_it() {
        let output = "the key is hun\u{1b}[1mter2 here\n";
        assert_eq!(
            last_lines(output, &["hunter2"]),
            "the key is [REDACTED] here"
        );
    }

    #[test]
    fn only_the_last_lines_stay_and_a_long_one_is_cut() {
        let mut output: String = (0..50).map(|line| format!("line {line}\n")).collect();
        output.push_str(&"x".repeat(1000));
        let shown = last_lines(&output, &[]);
        assert_eq!(shown.lines().count(), LAST_LINES);
        assert!(shown.starts_with("line 41\n"));
        assert_eq!(shown.lines().last().unwrap().len(), LONGEST_LINE);
    }

    #[test]
    fn output_without_end_takes_little_memory_and_shows_no_cut_line() {
        let mut tail = Tail::default();
        for _ in 0..1000 {
            tail.push(&[b'y'; 4096]);
            assert!(tail.bytes.len() <= KEPT);
        }
        tail.push(b"\nthe end\n");
        assert_eq!(tail.last_lines(&[]), "the end");
        let mut one_line = Tail::default();
        one_line.push(&vec![b'y'; KEPT + 1]);
        assert_eq!(one_line.last_lines(&[]), "");
    }
}
