mod wrong_pattern;

use std::io::{self, Read};
use std::ops::Range;

use grep_matcher::{LineTerminator, Matcher};
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{
    BinaryDetection, Searcher, SearcherBuilder, Sink, SinkError, SinkFinish, SinkMatch,
};

use crate::shown_line::ShownLine;

pub use wrong_pattern::WrongPattern;

const LARGEST_PATTERN: usize = 10 * 1024 * 1024;
const ONLY_IN_BINARY_FILES: u8 = 0;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextQuery {
    pub text: String,
    pub match_case: bool,
    pub whole_word: bool,
    pub is_pattern: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundLine {
    pub line: u32,
    pub column: u32,
    pub text: String,
    pub spans: Vec<Range<usize>>,
}

#[derive(Debug, Clone)]
pub struct TextPattern(RegexMatcher);

pub struct TextFinder {
    matcher: RegexMatcher,
    searcher: Searcher,
}

impl TextQuery {
    pub fn check(&self) -> Result<(), WrongPattern> {
        if self.is_pattern {
            wrong_pattern::check(&self.text)
        } else {
            Ok(())
        }
    }

    pub fn compile(&self) -> Result<TextPattern, WrongPattern> {
        self.check()?;
        RegexMatcherBuilder::new()
            .case_insensitive(!self.match_case)
            .word(self.whole_word)
            .fixed_strings(!self.is_pattern)
            .multi_line(true)
            .crlf(true)
            .size_limit(LARGEST_PATTERN)
            .build(&self.text)
            .map(TextPattern)
            .map_err(|error| WrongPattern::from(&error))
    }
}

impl TextPattern {
    pub fn finder(&self) -> TextFinder {
        TextFinder {
            matcher: self.0.clone(),
            searcher: SearcherBuilder::new()
                .line_terminator(LineTerminator::crlf())
                .binary_detection(BinaryDetection::quit(ONLY_IN_BINARY_FILES))
                .build(),
        }
    }
}

impl TextFinder {
    pub fn lines_in(&mut self, text: impl Read, most: usize) -> io::Result<Vec<FoundLine>> {
        let mut lines = Lines {
            matcher: &self.matcher,
            most,
            found: Vec::new(),
        };
        self.searcher
            .search_reader(&self.matcher, text, &mut lines)?;
        Ok(lines.found)
    }
}

struct Lines<'a> {
    matcher: &'a RegexMatcher,
    most: usize,
    found: Vec<FoundLine>,
}

impl Sink for Lines<'_> {
    type Error = io::Error;

    fn matched(&mut self, _: &Searcher, found: &SinkMatch<'_>) -> io::Result<bool> {
        let number = found.line_number().unwrap_or(1) - 1;
        self.found
            .push(found_line(self.matcher, number, found.bytes())?);
        Ok(self.found.len() < self.most)
    }

    fn finish(&mut self, _: &Searcher, end: &SinkFinish) -> io::Result<()> {
        if end.binary_byte_offset().is_some() {
            self.found.clear();
        }
        Ok(())
    }
}

fn found_line(matcher: &RegexMatcher, number: u64, line: &[u8]) -> io::Result<FoundLine> {
    let line = without_its_end(line);
    let mut places: Vec<Range<usize>> = Vec::new();
    matcher
        .find_iter(line, |found| {
            places.push(found.start()..found.end());
            true
        })
        .map_err(io::Error::error_message)?;
    let text = String::from_utf8_lossy(line);
    let in_the_text = |byte: usize| match std::str::from_utf8(line) {
        Ok(line) => line.floor_char_boundary(byte),
        Err(_) => text.floor_char_boundary(String::from_utf8_lossy(&line[..byte]).len()),
    };
    let places: Vec<Range<usize>> = places
        .into_iter()
        .map(|place| in_the_text(place.start)..in_the_text(place.end))
        .collect();
    let first = places.first().cloned().unwrap_or_default();
    let shown = ShownLine::around(&text, &first);
    Ok(FoundLine {
        line: small(number),
        column: u32::try_from(first.start).unwrap_or(u32::MAX),
        spans: places
            .iter()
            .map(|place| shown.place_of(place))
            .filter(|place| !place.is_empty())
            .collect(),
        text: shown.text,
    })
}

fn without_its_end(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

fn small(number: u64) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: usize = 100;

    fn plain(text: &str) -> TextQuery {
        TextQuery {
            text: text.to_string(),
            ..TextQuery::default()
        }
    }

    fn pattern(text: &str) -> TextQuery {
        TextQuery {
            is_pattern: true,
            ..plain(text)
        }
    }

    fn find(query: &TextQuery, text: impl AsRef<[u8]>) -> Vec<FoundLine> {
        let mut finder = query.compile().unwrap().finder();
        finder.lines_in(text.as_ref(), ALL).unwrap()
    }

    fn lines(query: &TextQuery, text: &str) -> Vec<u32> {
        find(query, text).iter().map(|found| found.line).collect()
    }

    fn matched(found: &FoundLine) -> Vec<&str> {
        let spans = found.spans.iter();
        spans.map(|span| &found.text[span.clone()]).collect()
    }

    #[test]
    fn a_line_has_its_place_its_text_and_every_match() {
        let found = find(&plain("retry"), "one\n\n    é retry(retry)\n");
        let line = FoundLine {
            line: 2,
            column: 7,
            text: "é retry(retry)".to_string(),
            spans: vec![3..8, 9..14],
        };
        assert_eq!(found, [line]);
    }

    #[test]
    fn each_switch_finds_fewer_lines() {
        let text = "fetch\nFetch\nfetchJson\n";
        let query = plain("fetch");
        assert_eq!(lines(&query, text), [0, 1, 2]);
        let match_case = TextQuery {
            match_case: true,
            ..query.clone()
        };
        assert_eq!(lines(&match_case, text), [0, 2]);
        let whole_word = TextQuery {
            whole_word: true,
            ..query
        };
        assert_eq!(lines(&whole_word, text), [0, 1]);
    }

    #[test]
    fn a_match_inside_a_letter_never_cuts_it() {
        let first_byte_of_a_letter = pattern(r"(?-u:\xC3)");
        for line in ["é retry".as_bytes(), b"\xC3\xA9\xFF retry"] {
            for found in find(&first_byte_of_a_letter, line) {
                for span in &found.spans {
                    assert!(found.text.get(span.clone()).is_some(), "{found:?}");
                }
            }
        }
    }

    #[test]
    fn text_is_no_pattern_until_you_say_so() {
        let text = "sleep(1)\nsleep\n";
        assert_eq!(lines(&plain("sleep(1)"), text), [0]);
        assert_eq!(lines(&plain("s.eep"), text), Vec::<u32>::new());
        assert_eq!(lines(&pattern(r"s.eep$"), text), [1]);
        let found = find(&pattern(r"sleep\(.+\)"), text);
        assert_eq!(matched(&found[0]), ["sleep(1)"]);
    }

    #[test]
    fn a_windows_line_ends_before_its_line_break() {
        let found = find(&pattern("two$"), "one\r\ntwo\r\n");
        assert_eq!((found[0].line, found[0].text.as_str()), (1, "two"));
    }

    #[test]
    fn a_pattern_that_matches_nothing_in_a_line_lights_nothing() {
        let found = find(&pattern("^"), "one\n");
        assert_eq!(found[0].text, "one");
        assert!(found[0].spans.is_empty());
    }

    #[test]
    fn it_stops_after_the_most_lines() {
        let mut finder = plain("a").compile().unwrap().finder();
        let found = finder.lines_in("a\na\na\n".as_bytes(), 2).unwrap();
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn a_binary_file_has_no_lines_wherever_its_zero_is() {
        assert!(find(&plain("retry"), b"retry\n\0").is_empty());
        let far = [b"retry\n".repeat(20), vec![b' '; 200_000], vec![0]].concat();
        assert!(find(&plain("retry"), far).is_empty());
    }

    #[test]
    fn text_that_is_not_utf_8_still_lights_the_match() {
        let found = find(&plain("retry"), b"\xe9\xff retry\n");
        assert_eq!(matched(&found[0]), ["retry"]);
    }

    #[test]
    fn a_line_break_in_a_pattern_is_an_error() {
        let error = pattern(r"one\ntwo").compile().unwrap_err();
        assert_eq!(
            error.to_string(),
            r"The pattern is wrong: “\n” can't match, because tako looks at one line at a time."
        );
    }

    #[test]
    fn a_pattern_that_gets_too_large_is_an_error() {
        let error = pattern(r"(\w{900}){900}").compile().unwrap_err();
        assert_eq!(
            error.to_string(),
            "The pattern is wrong: it's too large. Make it shorter."
        );
    }
}
