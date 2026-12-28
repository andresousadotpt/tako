use std::collections::{HashMap, HashSet};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use tako_protocol::index::CodeHit;
use tako_redact::redact_line;

use crate::index::chunks::{MARKDOWN, MAX_CODE_FILE_BYTES};
use crate::index::tokenizer::code_analyzer;

const MOST_CHARACTERS: usize = 300;
const CHARACTERS_BEFORE_THE_MATCH: usize = 40;
const CUT: char = '…';
const HEADING: char = '#';

pub fn fill(query: &str, hits: &mut [CodeHit], known_values: &[String]) {
    let wanted: HashSet<String> = words(query).into_iter().map(|word| word.text).collect();
    let mut texts: HashMap<PathBuf, Option<String>> = HashMap::new();
    for hit in hits {
        let text = texts
            .entry(hit.path.clone())
            .or_insert_with_key(|path| read(path));
        let lines = hit.start_line..=hit.end_line;
        let Some(text) = text else {
            continue;
        };
        let numbered = text.lines().zip(1u32..);
        let own_lines = numbered.filter(|(_, number)| lines.contains(number));
        let scores = if hit.lang.as_deref() == Some(MARKDOWN) {
            markdown_scores(own_lines, &wanted)
        } else {
            own_lines
                .map(|(line, number)| (matches(line, &wanted), number))
                .collect()
        };
        let best = scores
            .into_iter()
            .reduce(|best, next| if next.0 > best.0 { next } else { best });
        if let Some((_, number)) = best {
            hit.line = Some(number);
            hit.text = redact_line(text, number as usize - 1, known_values)
                .map(|line| short(line.trim(), &wanted));
        }
    }
}

fn markdown_scores<'a>(
    lines: impl Iterator<Item = (&'a str, u32)>,
    wanted: &HashSet<String>,
) -> Vec<(usize, u32)> {
    let mut from_the_heading = 0;
    lines
        .map(|(line, number)| {
            if line.trim().is_empty() {
                return (0, number);
            }
            let score = matches(line, wanted);
            if line.starts_with(HEADING) {
                from_the_heading = score;
                return (0, number);
            }
            (score + std::mem::take(&mut from_the_heading), number)
        })
        .collect()
}

struct Word {
    text: String,
    place: Range<usize>,
}

fn words(text: &str) -> Vec<Word> {
    let mut analyzer = code_analyzer();
    let mut stream = analyzer.token_stream(text);
    let mut words = Vec::new();
    while let Some(token) = stream.next() {
        words.push(Word {
            text: token.text.clone(),
            place: token.offset_from..token.offset_to,
        });
    }
    words
}

fn matches(line: &str, wanted: &HashSet<String>) -> usize {
    let found: HashSet<String> = words(line)
        .into_iter()
        .map(|word| word.text)
        .filter(|word| wanted.contains(word))
        .collect();
    found.len()
}

fn read(path: &Path) -> Option<String> {
    let is_small = fs::metadata(path).is_ok_and(|found| found.len() <= MAX_CODE_FILE_BYTES);
    let bytes = is_small.then(|| fs::read(path).ok()).flatten()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn short(line: &str, wanted: &HashSet<String>) -> String {
    if line.chars().count() <= MOST_CHARACTERS {
        return line.to_string();
    }
    let first_match = words(line)
        .into_iter()
        .find(|word| wanted.contains(&word.text))
        .map_or(0, |word| line[..word.place.start].chars().count());
    let start = first_match.saturating_sub(CHARACTERS_BEFORE_THE_MATCH);
    let mut rest = line.chars().skip(start);
    let mut shown = String::new();
    if start > 0 {
        shown.push(CUT);
    }
    let room = MOST_CHARACTERS - shown.chars().count() - 1;
    shown.extend(rest.by_ref().take(room));
    if rest.next().is_some() {
        shown.push(CUT);
    }
    shown
}

#[cfg(test)]
mod tests {
    use tako_testkit::sample;

    use super::*;

    fn best(query: &str, text: &str, known_values: &[String]) -> (Option<u32>, Option<String>) {
        best_in(None, query, text, known_values)
    }

    fn best_in(
        lang: Option<&str>,
        query: &str,
        text: &str,
        known_values: &[String],
    ) -> (Option<u32>, Option<String>) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("limits.md");
        fs::write(&path, text).unwrap();
        let mut hits = [CodeHit {
            path,
            start_line: 1,
            end_line: 60,
            symbol: None,
            lang: lang.map(str::to_string),
            repo: None,
            line: None,
            text: None,
            by_meaning: false,
        }];
        fill(query, &mut hits, known_values);
        let [hit] = hits;
        (hit.line, hit.text)
    }

    #[test]
    fn the_line_with_the_most_words_wins() {
        let text = "# Limits\n\nA limit.\n  The rate limit is 60.\nAnother rate limit.\n";
        let (line, shown) = best("rate limit", text, &[]);
        assert_eq!(line, Some(4));
        assert_eq!(shown.as_deref(), Some("The rate limit is 60."));
    }

    #[test]
    fn in_markdown_the_text_under_the_best_heading_wins() {
        let text =
            "# Handbook\n\nA job is one unit of work.\n\n## Job names\n\nStart with the team.\n";
        let (line, shown) = best_in(Some(MARKDOWN), "job names", text, &[]);
        assert_eq!(line, Some(7));
        assert_eq!(shown.as_deref(), Some("Start with the team."));
    }

    #[test]
    fn a_secret_in_the_line_is_removed() {
        let token = sample::github_token();
        let (_, shown) = best("deploy", &format!("deploy with {token} now\n"), &[]);
        assert_eq!(shown.as_deref(), Some("deploy with [REDACTED] now"));
        let known = ["blue-door".to_string()];
        let (_, shown) = best("deploy", "deploy with blue-door now\n", &known);
        assert_eq!(shown.as_deref(), Some("deploy with [REDACTED] now"));
    }

    #[test]
    fn a_long_line_is_cut_around_the_match() {
        let text = format!("{} needle {}", "é ".repeat(400), "b ".repeat(400));
        let (_, shown) = best("needle", &text, &[]);
        let shown = shown.unwrap();
        assert_eq!(shown.chars().count(), MOST_CHARACTERS);
        assert!(shown.starts_with(CUT) && shown.ends_with(CUT));
        assert!(shown.contains("needle"));
    }

    #[test]
    fn a_file_that_is_gone_has_no_line() {
        let mut hits = [CodeHit {
            path: PathBuf::from("/Users/example/gone.md"),
            start_line: 1,
            end_line: 3,
            symbol: None,
            lang: None,
            repo: None,
            line: None,
            text: None,
            by_meaning: false,
        }];
        fill("gone", &mut hits, &[]);
        assert_eq!((hits[0].line, &hits[0].text), (None, &None));
    }
}
