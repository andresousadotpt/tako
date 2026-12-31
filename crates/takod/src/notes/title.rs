const HEADING_MARK: char = '#';
const DEEPEST_HEADING: usize = 6;
const FENCES: [&str; 2] = ["```", "~~~"];
const MOST_LETTERS_IN_A_TITLE: usize = 80;
const MOST_FIRST_LETTERS: usize = 200;
const CUT: char = '…';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Titled {
    pub title: String,
    pub first_words: String,
}

pub fn of(text: &str) -> Option<Titled> {
    let lines: Vec<&str> = text.lines().collect();
    let (line, title) = first_heading(&lines).or_else(|| first_line(&lines))?;
    Some(Titled {
        title: cut(title, MOST_LETTERS_IN_A_TITLE),
        first_words: first_words(&lines[line + 1..]),
    })
}

fn first_heading<'a>(lines: &[&'a str]) -> Option<(usize, &'a str)> {
    let mut fence = None;
    for (number, line) in lines.iter().enumerate() {
        match (fence, fence_of(line)) {
            (None, Some(opened)) => fence = Some(opened),
            (Some(open), Some(closed)) if open == closed => fence = None,
            (None, None) => {
                if let Some(heading) = heading(line) {
                    return Some((number, heading));
                }
            }
            (Some(_), _) => {}
        }
    }
    None
}

fn fence_of(line: &str) -> Option<&'static str> {
    FENCES
        .into_iter()
        .find(|fence| line.trim_start().starts_with(fence))
}

fn heading(line: &str) -> Option<&str> {
    let text = line.trim_start_matches(HEADING_MARK);
    let depth = line.len() - text.len();
    let is_heading = (1..=DEEPEST_HEADING).contains(&depth) && text.starts_with([' ', '\t']);
    is_heading
        .then(|| text.trim().trim_end_matches(HEADING_MARK).trim_end())
        .filter(|text| !text.is_empty())
}

fn first_line<'a>(lines: &[&'a str]) -> Option<(usize, &'a str)> {
    lines
        .iter()
        .enumerate()
        .map(|(number, line)| (number, line.trim()))
        .find(|(_, line)| !line.is_empty())
}

fn first_words(lines: &[&str]) -> String {
    let words = lines
        .iter()
        .filter(|line| fence_of(line).is_none())
        .flat_map(|line| heading(line).unwrap_or(line).split_whitespace());
    let mut joined = String::new();
    for word in words {
        if !joined.is_empty() {
            joined.push(' ');
        }
        joined.push_str(word);
        if joined.chars().count() > MOST_FIRST_LETTERS {
            break;
        }
    }
    cut(&joined, MOST_FIRST_LETTERS)
}

pub fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let mut kept: String = text.chars().take(most - 1).collect();
    kept.truncate(kept.trim_end().len());
    kept.push(CUT);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(text: &str) -> String {
        of(text).unwrap().title
    }

    #[test]
    fn the_first_heading_is_the_title() {
        let titled = of("Before.\n\n## Idempotency keys ##\n\n### Why\n\nA retry\nsends twice.\n");
        let titled = titled.unwrap();
        assert_eq!(titled.title, "Idempotency keys");
        assert_eq!(titled.first_words, "Why A retry sends twice.");
    }

    #[test]
    fn with_no_heading_the_first_line_is_the_title() {
        let titled = of("\n  Check time.ts first.\n\nThen the tests.\n").unwrap();
        assert_eq!(titled.title, "Check time.ts first.");
        assert_eq!(titled.first_words, "Then the tests.");
    }

    #[test]
    fn a_mark_in_code_or_in_a_tag_is_no_heading() {
        assert_eq!(
            title("Run this\n```sh\n# a shell remark\n```\n"),
            "Run this"
        );
        assert_eq!(title("~~~\n```\n# not here\n~~~\n# Here\n"), "Here");
        assert_eq!(title("#idea for later\n"), "#idea for later");
        assert_eq!(title("#\nText\n# Title\n"), "Title");
    }

    #[test]
    fn a_long_title_is_cut_at_80_characters() {
        let long = title(&format!("# {}", "é".repeat(200)));
        assert_eq!(long.chars().count(), MOST_LETTERS_IN_A_TITLE);
        assert!(long.ends_with(CUT));
        assert_eq!(title(&"a".repeat(80)).chars().count(), 80);
    }

    #[test]
    fn a_long_note_shows_only_its_first_words() {
        let words = of(&format!("# Long\n\n{}", "word ".repeat(1_000))).unwrap();
        assert!(words.first_words.chars().count() <= MOST_FIRST_LETTERS);
        assert!(words.first_words.ends_with("word…"));
    }

    #[test]
    fn a_note_with_no_text_has_no_title() {
        assert_eq!(of(" \n\n"), None);
    }
}
