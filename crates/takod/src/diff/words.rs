use std::ops::Range;

use imara_diff::{Algorithm, Diff, InternedInput};
use tako_protocol::diff::ChangedWords;
use tako_protocol::task::DiffSide;

use super::patch::Block;

const LINE_ENDS: [&str; 2] = ["\r", "\n"];

struct Word<'a> {
    text: &'a str,
    line: usize,
    start: usize,
}

pub fn changed(old_lines: &[&str], new_lines: &[&str], block: &Block) -> Vec<ChangedWords> {
    if block.old.is_empty() || block.new.is_empty() {
        return Vec::new();
    }
    let old = words_in(old_lines, &block.old);
    let new = words_in(new_lines, &block.new);
    let mut input: InternedInput<&str> = InternedInput::default();
    input.update_before(old.iter().map(|word| word.text));
    input.update_after(new.iter().map(|word| word.text));
    let mut diff = Diff::compute(Algorithm::Histogram, &input);
    diff.postprocess_no_heuristic(&input);
    let (mut removed, mut added) = (Vec::new(), Vec::new());
    for hunk in diff.hunks() {
        removed.push(hunk.before.start as usize..hunk.before.end as usize);
        added.push(hunk.after.start as usize..hunk.after.end as usize);
    }
    let mut spans = spans(DiffSide::Old, &old, &removed);
    spans.extend(self::spans(DiffSide::New, &new, &added));
    spans
}

fn words_in<'a>(lines: &[&'a str], range: &Range<usize>) -> Vec<Word<'a>> {
    let mut words = Vec::new();
    for line in range.clone() {
        let mut start = 0;
        while let Some(text) = next_word(&lines[line][start..]) {
            words.push(Word { text, line, start });
            start += text.len();
        }
    }
    words
}

fn next_word(text: &str) -> Option<&str> {
    let first = text.chars().next()?;
    let end = if is_in_a_word(first) {
        text.find(|c| !is_in_a_word(c)).unwrap_or(text.len())
    } else {
        first.len_utf8()
    };
    Some(&text[..end])
}

fn is_in_a_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || (!c.is_ascii() && !c.is_whitespace())
}

fn spans(side: DiffSide, words: &[Word], changed: &[Range<usize>]) -> Vec<ChangedWords> {
    let mut spans: Vec<ChangedWords> = Vec::new();
    let changed_words = changed
        .iter()
        .flat_map(|range| &words[range.clone()])
        .filter(|word| !LINE_ENDS.contains(&word.text));
    for word in changed_words {
        let line = number(word.line + 1);
        let start = number(word.start);
        let end = number(word.start + word.text.len());
        match spans.last_mut() {
            Some(last) if last.line == line && last.end == start => last.end = end,
            _ => spans.push(ChangedWords {
                side,
                line,
                start,
                end,
            }),
        }
    }
    spans
}

fn number(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str) -> Vec<&str> {
        words_in(&[text], &(0..1))
            .iter()
            .map(|word| word.text)
            .collect()
    }

    #[test]
    fn splits_names_and_keeps_every_sign_apart() {
        assert_eq!(
            split("a_1 != b2.c;\n"),
            ["a_1", " ", "!", "=", " ", "b2", ".", "c", ";", "\n"]
        );
        assert_eq!(split("日本 é"), ["日本", " ", "é"]);
    }

    #[test]
    fn a_new_line_end_has_no_words() {
        let block = Block {
            old: 0..1,
            new: 0..1,
        };
        assert_eq!(changed(&["send();\r\n"], &["send();\n"], &block), []);
    }

    #[test]
    fn words_next_to_each_other_are_one_span() {
        let block = Block {
            old: 0..1,
            new: 0..1,
        };
        let spans = changed(&["send(a);\n"], &["send(a.b.c);\n"], &block);
        let expected = ChangedWords {
            side: DiffSide::New,
            line: 1,
            start: 6,
            end: 10,
        };
        assert_eq!(spans, [expected]);
    }
}
