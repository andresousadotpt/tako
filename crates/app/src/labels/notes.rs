use std::env;
use std::path::Path;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::note::{Note, WrittenBy};
use tako_protocol::storage::FileError;
use tako_protocol::{CallError, code};
use tako_terminal::visible;

use crate::editor::file_size;
use crate::editor::file_store::{CantOpen, CantSave, WhyNot};
use crate::labels::{home_path, how_long_ago, with_commas};

pub const TITLE: &str = "Notes";
pub const WHAT_IT_IS: &str =
    "Anything you want to keep, as Markdown. Yours, from sessions, and from bots.";
pub const OPEN_IT: &str = "Open it";
pub const NO_ANSWER_YET: &str = "There's no answer to save yet.";
const SAVE_THE_ANSWER: [&str; 2] = ["save this", "save this as a note"];

pub fn asks_to_save_the_answer(message: &str) -> bool {
    let words = message.trim();
    let words = words.strip_suffix('.').unwrap_or(words).to_lowercase();
    SAVE_THE_ANSWER.contains(&words.as_str())
}

pub fn cant_save_the_answer(error: &CallError) -> String {
    match error {
        CallError::Rpc(error) if error.code == code::INVALID_REQUEST => error.message.clone(),
        error => format!("tako can't save this as a note: {error}"),
    }
}

pub fn cant_search_notes(error: &str) -> String {
    format!("tako can't search your notes: {error}")
}

pub const NEW_NOTE: &str = "New note";
pub const NEW_NOTE_BUTTON: &str = "+ New note";
pub const OR_PRESS_ITS_KEYS: &str = "or press ⌥⌘N";
pub const HOW_TO_MAKE_ONE: &str = "To make a note, press ⌥⌘N, or type “note” in ⌘K.";
pub const ALL_NOTES: &str = "All notes";
pub const NO_NOTES_YET: &str = "No notes yet";
pub const WHY_WRITE: &str =
    "Write down anything you want to keep, in Markdown. Your own words help you remember.";
pub const WHERE_NOTES_COME_FROM: &str = "A note can come from a session too: say “save this”. Notes from bots and tako are marked, so your own words stay first.";
pub const AN_EXAMPLE: &str = "An example";
pub const EXAMPLE: &str = "# Idempotency keys\n\nA retry sends the same write again. The server needs a way to see it's a repeat.\n\n- Every write gets a key\n- A retry reuses the key";
pub const EXAMPLE_BOTTOM_LINE: &str = "You · AP routes/sync.ts · today";

pub const ALL: &str = "All";
pub const YOU: &str = "You";
pub const BOTS: &str = "Bots";
pub const TAKO: &str = "tako";
pub const BOT: &str = "Bot";
pub const REPO: &str = "Repo";
pub const AREA: &str = "Area";
pub const ALL_REPOS: &str = "All repos";
pub const NO_REPO: &str = "No repo";
pub const ALL_AREAS: &str = "All areas";
pub const CONCEPTS: &str = "Concepts";
pub const CODE: &str = "Code";
pub const NO_AREA_YET: &str = "No note links to an area yet.";
pub const HOW_TO_LINK: &str = "Open a note, then + Link.";

pub const CHECK_THE_SPELLING: &str = "Check the spelling, or try fewer words.";
pub const CLEAR_SEARCH: &str = "Clear search";
pub const CLEAR_FILTERS: &str = "Clear filters";
pub const SHOW_ALL_NOTES: &str = "Show all notes";
pub const BOTS_CAN_SAVE: &str = "A bot can save what it finds as a note.";
pub const NO_NOTE_FITS: &str = "No note fits these filters.";

pub const CANT_LIST: &str = "tako can't list your notes";
pub const OPEN: &str = "Open";
pub const COPY_ITS_PATH: &str = "Copy its path";
pub const DELETE_NOTE: &str = "Delete note";
pub const DELETE_KEY: &str = "⌫";

pub const WRITE_ANYTHING: &str = "Write anything. The first line is its title.";
pub const TEXT_OF_THE_NOTE: &str = "Text of the note";
pub const LINKED_TO: &str = "Linked to";
pub const LINKS_TO_NOTHING: &str = "Links to nothing";
pub const ADD_A_LINK: &str = "+ Link";
pub const YOUR_REPOS: &str = "Your repos";
pub const SEARCH: &str = "Search";
pub const FILE: &str = "file";
pub const FOLDER: &str = "folder";
pub const CONCEPT: &str = "concept";
pub const THE_SCRIBE_ADDS_CONCEPTS: &str = "The Scribe adds concepts as you work.";
pub const FROM_A_SESSION: &str = "from a session";

pub const NO_FILE_YET: &str = "No file until you type";
pub const SAVED_WHEN_THE_LINE_ENDS: &str = "Saved when the line ends";
pub const SAVED: &str = "saved";
pub const SAVING: &str = "saving…";
pub const NOT_SAVED: &str = "not saved";
pub const IT_IS_NOT_SAVED: &str = "Not saved";
pub const WAITING_FOR_TAKOD: &str = "Waiting for takod…";
pub const SHOWN_TO_EVERY_ARM: &str = "Shown to every arm";
pub const NOT_SHOWN_TO_ARMS: &str = "Not shown to arms";

pub const HOW_TO_FIX_THE_FIELDS: &str =
    "Fix them here, and the filters and + Link work again. No arm sees this note.";
pub const CANT_OPEN: &str = "tako can't open this note";
pub const CHANGED_ON_DISK: &str = "This note changed on disk.";
pub const YOU_HAVE_UNSAVED_TEXT: &str = "You have unsaved text.";
pub const IS_NOT_TEXT_NOW: &str = "The file isn't text now, or it's too big.";
pub const DELETED_ON_DISK: &str = "This note was deleted on disk.";
pub const THE_ONLY_COPY: &str = "The text here is the only copy.";
pub const COMPARE: &str = "Compare";
pub const BACK: &str = "Back";
pub const KEEP_MINE: &str = "Keep mine";
pub const TAKE_THEIRS: &str = "Take theirs";
pub const CLOSE: &str = "Close";
pub const SAVE_IT_AGAIN: &str = "Save it again";
pub const ON_DISK: &str = "On disk";

const THE_MOST: &str = "The most is 1 MB.";
const LONGEST_QUERY: usize = 60;

pub fn search(notes: usize) -> String {
    match notes {
        1 => "Search 1 note".to_string(),
        notes => format!("Search {} notes", with_commas(notes)),
    }
}

pub fn indexing(notes: usize) -> String {
    format!("Indexing… {} notes so far", with_commas(notes))
}

pub fn deleted(title: &str) -> String {
    format!("Deleted “{title}”.")
}

pub fn cant_open(why: &str) -> String {
    format!("tako can't open this note: {why}")
}

pub fn cant_change(why: &str) -> String {
    let why = without_its_code(why);
    let why = why.trim_end_matches('.');
    format!("tako can't change this note: {why}. Nothing is different.")
}

pub fn no_note_matches(query: &str) -> String {
    format!("No note matches “{}”", cut(query))
}

pub fn no_note_with_the_filters(by: Option<WrittenBy>, about: Option<&str>, query: &str) -> String {
    let who = match by {
        None => "note",
        Some(WrittenBy::You) => "note by you",
        Some(WrittenBy::Bot) => "bot note",
        Some(WrittenBy::Tako) => "tako note",
    };
    let place = about
        .map(|about| format!(" in {about}"))
        .unwrap_or_default();
    format!("No {who}{place} matches “{}”", cut(query))
}

pub fn no_notes_from(by: WrittenBy) -> &'static str {
    match by {
        WrittenBy::You => "No notes by you yet",
        WrittenBy::Bot => "No notes from bots yet",
        WrittenBy::Tako => "No notes from tako yet",
    }
}

pub fn match_without_the_filters(notes: u32) -> String {
    match notes {
        0 => "No note matches without the filters.".to_string(),
        1 => "1 note matches without the filters.".to_string(),
        notes => format!(
            "{} notes match without the filters.",
            with_commas(notes as usize)
        ),
    }
}

fn cut(query: &str) -> String {
    if query.chars().count() <= LONGEST_QUERY {
        return query.to_string();
    }
    let start: String = query.chars().take(LONGEST_QUERY).collect();
    let whole_words = start
        .rsplit_once(' ')
        .map_or(start.as_str(), |(words, _)| words);
    format!("{whole_words}…")
}

pub fn who(note: &Note) -> Option<String> {
    match (&note.name, note.by?) {
        (Some(name), WrittenBy::Bot | WrittenBy::Tako) => Some(visible(name)),
        (_, WrittenBy::You) => Some(YOU.to_string()),
        (None, WrittenBy::Bot | WrittenBy::Tako) => None,
    }
}

pub fn wrote_this(note: &Note) -> Option<String> {
    let who = match (&note.name, note.by?) {
        (_, WrittenBy::You) => YOU.to_string(),
        (Some(name), _) => visible(name),
        (None, WrittenBy::Bot) => "A bot".to_string(),
        (None, WrittenBy::Tako) => TAKO.to_string(),
    };
    Some(format!("{who} wrote this"))
}

pub fn when(note: &Note) -> String {
    let Ok(changed) = note.changed_at.parse::<Timestamp>() else {
        return String::new();
    };
    how_long_ago(changed, Timestamp::now(), &TimeZone::system())
}

pub fn edited(note: &Note) -> String {
    format!("edited {}", when(note))
}

pub fn concept(name: &str) -> String {
    format!("concept: {}", visible(name))
}

pub fn shown_to_arms_in(repo: &str) -> String {
    format!("Shown to arms in {repo}")
}

pub fn shown_path(path: &Path) -> String {
    visible(&home_path(path, env::home_dir().as_deref()))
}

pub fn file_name(note: &Note) -> String {
    let name = note.path.file_name().unwrap_or_default();
    visible(&name.to_string_lossy())
}

fn size_of(bytes: u64) -> String {
    file_size(bytes).replace(".0 MB", " MB")
}

pub fn why_it_has_no_words(error: &FileError, size: Option<u64>) -> String {
    match error.message.as_str() {
        Note::TOO_BIG => match size {
            Some(size) => format!("Too big: {}. The most is 1 MB", size_of(size)),
            None => "Too big. The most is 1 MB".to_string(),
        },
        Note::NOT_TEXT => "Its text isn't UTF-8".to_string(),
        _ => match error.line {
            Some(line) => format!("Can't read its first lines: line {line}"),
            None => "Can't read its first lines".to_string(),
        },
    }
}

pub fn cant_read_the_fields(error: &FileError) -> String {
    let place = match (error.line, error.column) {
        (Some(line), Some(column)) => format!("line {line}, column {column}"),
        (Some(line), None) => format!("line {line}"),
        (None, _) => visible(error.message.trim_end_matches('.')),
    };
    format!("tako can't read the first lines of this note: {place}")
}

pub fn why_it_doesnt_open(error: Option<&FileError>, size: Option<u64>) -> String {
    match error.map(|error| error.message.as_str()) {
        Some(Note::TOO_BIG) => match size {
            Some(size) => format!("It's {}. {THE_MOST}", size_of(size)),
            None => format!("It's too big. {THE_MOST}"),
        },
        _ => "Its text isn't UTF-8.".to_string(),
    }
}

pub fn why_the_file_doesnt_open(file: &CantOpen) -> String {
    match &file.reason {
        WhyNot::Binary | WhyNot::OtherEncoding => "Its text isn't UTF-8.".to_string(),
        WhyNot::TooBig => why_it_doesnt_open(None, file.size),
        WhyNot::Folder | WhyNot::NotAFile => "It isn't a file.".to_string(),
        WhyNot::NotThere => "It isn't there anymore. It was moved or deleted.".to_string(),
        WhyNot::PermissionDenied | WhyNot::BlockedByMacOs => "Permission denied.".to_string(),
        WhyNot::Failed(why) => format!("macOS says: {why}."),
    }
}

pub fn why_a_save_fails(error: &CantSave) -> String {
    match error {
        CantSave::ChangedOnDisk => "it changed on disk".to_string(),
        CantSave::DeletedOnDisk => "it was deleted on disk".to_string(),
        CantSave::OutsideTheSession => "it isn't in your notes folder now".to_string(),
        CantSave::PermissionDenied | CantSave::BlockedByMacOs => "Permission denied".to_string(),
        CantSave::StoppedHalfway { old_text_is_in } => {
            format!("it stopped halfway. Your old text is in {old_text_is_in}")
        }
        CantSave::Failed(why) => without_its_code(why),
    }
}

pub fn cant_read_it_again(file: &CantOpen) -> String {
    let why = why_the_file_doesnt_open(file);
    format!("it's in its file, but it doesn't open. {why}")
}

pub fn cant_save(why: &str) -> String {
    format!("tako can't save this note: {why}")
}

pub fn without_its_code(why: &str) -> String {
    match why.rsplit_once(" (os error ") {
        Some((words, code)) if code.trim_end_matches(')').parse::<i32>().is_ok() => {
            words.to_string()
        }
        _ => why.to_string(),
    }
}

pub fn files_in(repo: &str) -> String {
    format!("Files and folders in {repo}")
}

pub fn this_note_is_about(repo: &str) -> String {
    format!("This note is about {repo}")
}

pub fn remove_it_first(repo: &str) -> String {
    format!("Remove {repo} to pick another repo.")
}

pub fn nothing_has(query: &str) -> String {
    format!("No file or concept has “{}”.", cut(query))
}

pub fn remove_the_link(to: &str) -> String {
    format!("Remove the link to {to}")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn only_a_whole_message_saves_the_answer() {
        for message in [
            "save this",
            "Save this.",
            " SAVE THIS AS A NOTE ",
            "save this as a note.",
        ] {
            assert!(asks_to_save_the_answer(message), "{message:?}");
        }
        for message in [
            "",
            "save",
            "save this file",
            "please save this",
            "save this..",
            "save this?",
        ] {
            assert!(!asks_to_save_the_answer(message), "{message:?}");
        }
    }

    fn error(message: &str, line: Option<u64>, column: Option<u64>) -> FileError {
        FileError {
            path: PathBuf::from("a.md"),
            line,
            column,
            message: message.to_string(),
        }
    }

    #[test]
    fn a_row_says_why_it_has_no_words() {
        let words = |error, size| why_it_has_no_words(&error, size);
        let too_big = error(Note::TOO_BIG, None, None);
        let four = Some(4 * 1024 * 1024);
        assert_eq!(words(too_big, four), "Too big: 4 MB. The most is 1 MB");
        let broken = error("a bad value", Some(3), Some(5));
        assert_eq!(
            cant_read_the_fields(&broken),
            "tako can't read the first lines of this note: line 3, column 5"
        );
        assert_eq!(words(broken, None), "Can't read its first lines: line 3");
        assert_eq!(
            words(error(Note::NOT_TEXT, None, None), None),
            "Its text isn't UTF-8"
        );
    }

    #[test]
    fn an_error_of_macos_loses_its_number() {
        let full = "No space left on device (os error 28)";
        assert_eq!(without_its_code(full), "No space left on device");
        assert_eq!(without_its_code("a (b)"), "a (b)");
        let changed = "tako can't change this note: the file changed. Nothing is different.";
        assert_eq!(cant_change("the file changed"), changed);
    }

    #[test]
    fn a_long_search_is_cut_between_two_words() {
        let query = "why does the retry send the same key twice when the server is down";
        let title = no_note_matches(query);
        assert_eq!(
            title,
            "No note matches “why does the retry send the same key twice when the server…”"
        );
        assert_eq!(no_note_matches("retry"), "No note matches “retry”");
    }

    #[test]
    fn a_title_names_the_filters() {
        let title = |by, about| no_note_with_the_filters(by, about, "retry");
        let bots = title(Some(WrittenBy::Bot), Some("web"));
        assert_eq!(bots, "No bot note in web matches “retry”");
        assert_eq!(title(None, Some("web")), "No note in web matches “retry”");
    }
}
