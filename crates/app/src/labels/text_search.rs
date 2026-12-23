use tako_protocol::file::MAX_FOUND_LINES;
use tako_search::text::WrongPattern;

use super::with_commas;

pub const TEXT_SEARCH: &str = "Text search";
pub const TEXT: &str = "Text";
pub const MATCH_CASE: &str = "Match case";
pub const WHOLE_WORD: &str = "Whole word";
pub const PATTERN: &str = "Pattern";
pub const TYPE_THE_TEXT: &str = "Type the text to find.";
pub const WHAT_IT_SKIPS: &str =
    "tako skips files that git ignores, binary files, and files over 20 MB.";
pub const LOOKS_IN_A_SESSION: &str = "tako looks in the files of a session.";
pub const WITH_YOUR_UNSAVED_TEXT: &str = "with your unsaved text";
pub const TYPE_MORE: &str = "Type more to see fewer.";
pub const SHOWS_MORE: &str = "⇧⌘F shows more";
pub const CLOSE_HINT: &str = "Esc close";

pub fn looks_in(folders: &[String]) -> String {
    let folders = all_of(folders);
    format!("tako looks in every file of {folders} that git doesn't ignore.")
}

pub fn searching_in(folders: &[String]) -> String {
    format!("Searching {}…", all_of(folders))
}

pub fn no_text_matches(text: &str) -> String {
    format!("No text matches “{text}”")
}

pub fn found_in(lines: usize, files: usize) -> String {
    let noun = if files == 1 { "file" } else { "files" };
    format!("{} in {} {noun}", with_commas(lines), with_commas(files))
}

pub fn found_so_far(lines: usize) -> String {
    format!("{} so far", with_commas(lines))
}

pub fn only_the_first() -> String {
    format!("The first {}", with_commas(MAX_FOUND_LINES))
}

pub fn cant_read(folder: &str, reason: &str) -> String {
    format!("{}: {reason}", super::cant_read(folder))
}

pub fn cant_search_text(error: &str) -> String {
    format!("tako can't search text: {error}")
}

pub fn wrong_pattern(wrong: &WrongPattern) -> String {
    format!("{wrong} To find the text as it is, turn off Pattern.")
}

fn all_of(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [name] => name.clone(),
        [one, other] => format!("{one} and {other}"),
        [first @ .., last] => format!("{}, and {last}", first.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn the_folders_read_like_a_sentence() {
        assert_eq!(searching_in(&names(&["web"])), "Searching web…");
        assert_eq!(
            searching_in(&names(&["web", "api"])),
            "Searching web and api…"
        );
        assert_eq!(
            looks_in(&names(&["sync-service", "web", "api"])),
            "tako looks in every file of sync-service, web, and api that git doesn't ignore."
        );
    }

    #[test]
    fn the_count_says_how_many_files() {
        assert_eq!(found_in(5, 4), "5 in 4 files");
        assert_eq!(found_in(1, 1), "1 in 1 file");
        assert_eq!(only_the_first(), "The first 1,000");
    }
}
