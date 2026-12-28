use crate::loops::handoff::Handoff;

const MOST_CHARS: usize = 200;
const CUT: char = '…';
const ENDS: [char; 3] = ['.', '!', '?'];
const LIST_MARKS: [&str; 2] = ["- ", "* "];

pub fn first_sentence_of_the_summary(message: &str) -> Option<String> {
    let handoff = Handoff::read(message);
    let line = handoff.summary.lines().map(str::trim);
    let line = line
        .map(without_a_list_mark)
        .find(|line| !line.is_empty())?;
    Some(cut(first_sentence(line)))
}

pub fn cut(text: &str) -> String {
    if text.chars().count() <= MOST_CHARS {
        return text.to_string();
    }
    let kept = text.chars().take(MOST_CHARS - 1);
    kept.chain([CUT]).collect()
}

fn without_a_list_mark(line: &str) -> &str {
    let marked = LIST_MARKS.iter().find_map(|mark| line.strip_prefix(mark));
    marked.unwrap_or(line)
}

fn first_sentence(line: &str) -> &str {
    let ends_here = |(at, end): (usize, char)| {
        let after = at + end.len_utf8();
        let is_followed_by_a_space = line[after..].starts_with(char::is_whitespace);
        (ENDS.contains(&end) && is_followed_by_a_space).then_some(after)
    };
    let end = line.char_indices().find_map(ends_here);
    end.map_or(line, |end| &line[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_first_sentence_under_summary() {
        for (summary, sentence) in [
            ("All 14 tests pass. I ran them twice.", "All 14 tests pass."),
            ("- It took 1.2 s\n- Nothing failed", "It took 1.2 s"),
            ("\nDoes it stop? Yes.", "Does it stop?"),
        ] {
            let message = format!("I'm done.\n\n## Summary\n{summary}\n\n## Decisions\nnone\n");
            let says = first_sentence_of_the_summary(&message);
            assert_eq!(says.as_deref(), Some(sentence));
        }
        assert_eq!(first_sentence_of_the_summary(""), None);
    }

    #[test]
    fn a_long_sentence_is_cut() {
        let says = cut(&"é".repeat(300));
        assert_eq!(says.chars().count(), MOST_CHARS);
        assert!(says.ends_with(CUT));
    }
}
