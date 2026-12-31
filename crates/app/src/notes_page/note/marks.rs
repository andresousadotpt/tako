use std::ops::Range;

const NEW_ADDRESS: &str = "https://";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Heading1,
    Heading2,
    Bold,
    Italic,
    Bullet,
    Number,
    CheckBox,
    Link,
    Code,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub old: Range<usize>,
    pub new: String,
    pub selected: Range<usize>,
}

enum Kind {
    OfTheLine,
    Around(&'static str),
    Address,
}

impl Mark {
    pub const ALL: [Mark; 9] = [
        Mark::Heading1,
        Mark::Heading2,
        Mark::Bold,
        Mark::Italic,
        Mark::Bullet,
        Mark::Number,
        Mark::CheckBox,
        Mark::Link,
        Mark::Code,
    ];

    fn kind(self) -> Kind {
        match self {
            Mark::Heading1 | Mark::Heading2 | Mark::Bullet | Mark::Number | Mark::CheckBox => {
                Kind::OfTheLine
            }
            Mark::Bold => Kind::Around("**"),
            Mark::Italic => Kind::Around("*"),
            Mark::Code => Kind::Around("`"),
            Mark::Link => Kind::Address,
        }
    }

    pub fn is_on(self, text: &str, selected: &Range<usize>) -> bool {
        match self.kind() {
            Kind::OfTheLine => {
                let lines = lines_of(text, selected);
                text[lines]
                    .split('\n')
                    .all(|line| mark_of(line).0 == Some(self))
            }
            Kind::Around(sign) => pair_around(text, selected, sign).is_some(),
            Kind::Address => false,
        }
    }

    pub fn change(self, text: &str, selected: &Range<usize>) -> Change {
        match self.kind() {
            Kind::OfTheLine => self.change_the_lines(text, selected),
            Kind::Around(sign) => change_around(text, selected, sign),
            Kind::Address => add_an_address(text, selected),
        }
    }

    fn sign_of_line(self, number: usize) -> String {
        match self {
            Mark::Heading1 => "# ".to_string(),
            Mark::Heading2 => "## ".to_string(),
            Mark::Bullet => "- ".to_string(),
            Mark::CheckBox => "- [ ] ".to_string(),
            Mark::Number => format!("{number}. "),
            Mark::Bold | Mark::Italic | Mark::Link | Mark::Code => String::new(),
        }
    }

    fn change_the_lines(self, text: &str, selected: &Range<usize>) -> Change {
        let lines = lines_of(text, selected);
        let removes = self.is_on(text, selected);
        let changed: Vec<String> = text[lines.clone()]
            .split('\n')
            .enumerate()
            .map(|(place, line)| {
                let words = &line[mark_of(line).1..];
                let sign = if removes {
                    String::new()
                } else {
                    self.sign_of_line(place + 1)
                };
                format!("{sign}{words}")
            })
            .collect();
        let new = changed.join("\n");
        let end = lines.start + new.len();
        let caret_is_enough = selected.is_empty() || changed.len() == 1;
        let selected = if caret_is_enough {
            let from_the_end = lines.end - selected.end;
            let caret = end.saturating_sub(from_the_end).max(lines.start);
            caret..caret
        } else {
            lines.start..end
        };
        Change {
            old: lines,
            new,
            selected,
        }
    }
}

fn lines_of(text: &str, selected: &Range<usize>) -> Range<usize> {
    let start = text[..selected.start].rfind('\n').map_or(0, |end| end + 1);
    let end = text[selected.end..].find('\n');
    start..end.map_or(text.len(), |length| selected.end + length)
}

fn mark_of(line: &str) -> (Option<Mark>, usize) {
    let signs = [
        ("# ", Mark::Heading1),
        ("## ", Mark::Heading2),
        ("- [ ] ", Mark::CheckBox),
        ("- [x] ", Mark::CheckBox),
        ("- ", Mark::Bullet),
        ("* ", Mark::Bullet),
    ];
    for (sign, mark) in signs {
        if line.starts_with(sign) {
            return (Some(mark), sign.len());
        }
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && line[digits..].starts_with(". ") {
        return (Some(Mark::Number), digits + 2);
    }
    (None, 0)
}

fn pair_around(text: &str, selected: &Range<usize>, sign: &str) -> Option<(usize, usize)> {
    let line = lines_of(text, selected);
    let places = places_of(&text[line.clone()], sign);
    let (pairs, _) = places.as_chunks();
    pairs.iter().find_map(|[opens, closes]| {
        let (start, end) = (line.start + opens, line.start + closes);
        let holds_it = start <= selected.start && selected.end <= end + sign.len();
        holds_it.then_some((start, end))
    })
}

fn places_of(line: &str, sign: &str) -> Vec<usize> {
    let letter = sign.as_bytes()[0];
    let bytes = line.as_bytes();
    let mut places = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != letter {
            at += 1;
            continue;
        }
        let run = bytes[at..].iter().take_while(|own| **own == letter).count();
        let is_this_sign = match (sign, run) {
            ("*", run) => run % 2 == 1,
            ("**", run) => run >= 2,
            _ => run == sign.len(),
        };
        let is_a_list = letter == b'*' && at == 0 && bytes.get(1) == Some(&b' ');
        if is_this_sign && !is_a_list {
            places.push(at);
        }
        at += run;
    }
    places
}

fn change_around(text: &str, selected: &Range<usize>, sign: &str) -> Change {
    if let Some((start, end)) = pair_around(text, selected, sign) {
        let words = &text[start + sign.len()..end];
        let moved = |place: usize| {
            let in_the_words = place.saturating_sub(start + sign.len()).min(words.len());
            start + in_the_words
        };
        return Change {
            old: start..end + sign.len(),
            new: words.to_string(),
            selected: moved(selected.start)..moved(selected.end),
        };
    }
    let words = words_or_the_one_here(text, selected);
    let new = format!("{sign}{}{sign}", &text[words.clone()]);
    let start = words.start + sign.len();
    Change {
        selected: start..start + words.len(),
        old: words,
        new,
    }
}

fn add_an_address(text: &str, selected: &Range<usize>) -> Change {
    let words = words_or_the_one_here(text, selected);
    let before = format!("[{}](", &text[words.clone()]);
    let selected = if words.is_empty() {
        words.start + 1..words.start + 1
    } else {
        let start = words.start + before.len();
        start..start + NEW_ADDRESS.len()
    };
    Change {
        selected,
        new: format!("{before}{NEW_ADDRESS})"),
        old: words,
    }
}

fn words_or_the_one_here(text: &str, selected: &Range<usize>) -> Range<usize> {
    if !selected.is_empty() {
        return selected.clone();
    }
    let is_in_a_word = |letter: &char| letter.is_alphanumeric();
    let before = text[..selected.start].chars().rev();
    let after = text[selected.start..].chars();
    let length = |letters: &mut dyn Iterator<Item = char>| -> usize {
        letters.take_while(is_in_a_word).map(char::len_utf8).sum()
    };
    let (before, after) = (
        length(&mut before.into_iter()),
        length(&mut after.into_iter()),
    );
    selected.start - before..selected.start + after
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(mark: Mark, marked: &str) -> String {
        let start = marked.find('[').unwrap();
        let end = marked.find(']').unwrap() - 1;
        let text = marked.replacen('[', "", 1).replacen(']', "", 1);
        let change = mark.change(&text, &(start..end));
        let mut new = text;
        new.replace_range(change.old, &change.new);
        new.insert(change.selected.end, ']');
        new.insert(change.selected.start, '[');
        new
    }

    #[test]
    fn a_line_gets_a_mark_loses_it_and_swaps_it() {
        assert_eq!(apply(Mark::Heading1, "Ke[]ys"), "# Ke[]ys");
        assert_eq!(apply(Mark::Heading1, "# Ke[]ys"), "Ke[]ys");
        assert_eq!(apply(Mark::Heading2, "# Ke[]ys"), "## Ke[]ys");
        assert_eq!(
            apply(Mark::CheckBox, "a\n- Ke[]ys\nb"),
            "a\n- [ ] Ke[]ys\nb"
        );
        assert_eq!(apply(Mark::Bullet, "[]"), "- []");
    }

    #[test]
    fn every_selected_line_gets_the_mark() {
        assert_eq!(
            apply(Mark::Number, "[one\ntwo]\nthree"),
            "[1. one\n2. two]\nthree"
        );
        assert_eq!(apply(Mark::Number, "[1. one\n2. two]"), "[one\ntwo]");
        assert_eq!(apply(Mark::Bullet, "[- one\ntwo]"), "[- one\n- two]");
    }

    #[test]
    fn a_word_or_a_selection_gets_marks_around_it() {
        assert_eq!(
            apply(Mark::Bold, "A retry reu[]ses it"),
            "A retry **[reuses]** it"
        );
        assert_eq!(
            apply(Mark::Bold, "A [retry reuses] it"),
            "A **[retry reuses]** it"
        );
        assert_eq!(apply(Mark::Italic, "é[]"), "*[é]*");
        assert_eq!(apply(Mark::Code, "a [] b"), "a `[]` b");
    }

    #[test]
    fn marks_around_the_caret_go_away() {
        assert_eq!(apply(Mark::Bold, "A **reu[]ses** it"), "A reu[]ses it");
        assert_eq!(apply(Mark::Bold, "A [**reuses**] it"), "A [reuses] it");
        assert_eq!(
            apply(Mark::Italic, "A *reu[]ses* **it**"),
            "A reu[]ses **it**"
        );
    }

    #[test]
    fn italic_and_bold_are_two_marks() {
        let text = "A **reuses** and *keeps*";
        assert!(Mark::Bold.is_on(text, &(5..5)));
        assert!(!Mark::Italic.is_on(text, &(5..5)));
        assert!(Mark::Italic.is_on(text, &(20..20)));
        assert!(!Mark::Bold.is_on(text, &(20..20)));
        assert!(!Mark::Italic.is_on("* one *", &(3..3)));
    }

    #[test]
    fn a_link_selects_its_address_or_waits_for_its_words() {
        let change = Mark::Link.change("the docs", &(4..8));
        assert_eq!(change.new, "[docs](https://)");
        assert_eq!(change.selected, 11..19);
        let change = Mark::Link.change("", &(0..0));
        assert_eq!(
            (change.new.as_str(), change.selected),
            ("[](https://)", 1..1)
        );
    }
}
