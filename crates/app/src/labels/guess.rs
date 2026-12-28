use tako_protocol::task::Confidence;

pub const QUICK_GUESS: &str = "Quick guess while arms work";
pub const ESC: &str = "Esc";
pub const DONT_KNOW: &str = "I don't know";
pub const SOMETHING_ELSE: &str = "Something else (type or talk)";
pub const SEARCH_FILES: &str = "Search files";
pub const NO_FILE_MATCHES: &str = "No file matches.";
pub const IN_YOUR_OWN_WORDS: &str = "In your own words";
pub const HOW_SURE: &str = "How sure?";
pub const YOUR_GUESS: &str = "Your guess";
pub const NO_GUESS: &str = "No guess";
pub const HIDDEN: &str = "Hidden until you guess";
pub const PEEK_ANYWAY: &str = "Peek anyway";
pub const PEEKING_SKIPS_IT: &str = "Peeking skips this guess. No harm.";
pub const STEPS_SHOW_LATER: &str = "The steps show when your guess is in.";
pub const SEND_YOUR_GUESS: &str = "send your guess";

pub fn time_left(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub fn sure(confidence: Confidence) -> &'static str {
    match confidence {
        Confidence::Guessing => "Guessing",
        Confidence::FairlySure => "Fairly sure",
        Confidence::Certain => "Certain",
    }
}

pub fn how_sure(files: usize) -> String {
    match files {
        0 => HOW_SURE.to_string(),
        1 => format!("1 file. {HOW_SURE}"),
        many => format!("{many} files. {HOW_SURE}"),
    }
}

pub fn files_changed(files: u32) -> String {
    match files {
        1 => "1 file changed.".to_string(),
        many => format!("{many} files changed."),
    }
}

pub fn findings(count: usize) -> String {
    match count {
        1 => "1 finding.".to_string(),
        many => format!("{many} findings."),
    }
}

pub fn thats_fine(writer: &str) -> String {
    format!("That's fine. You'll see what the {writer} did, and why.")
}

pub fn thats_fine_until(finder: &str) -> String {
    format!("That's fine. You'll see what the {finder} found, and why it matters.")
}

pub fn next_to_the_result(writer: &str) -> String {
    format!("Next to the result when the {writer} is done.")
}

pub fn steps(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => "1 step".to_string(),
        many => format!("{many} steps"),
    }
}

pub fn for_you(arms_working: usize) -> String {
    match arms_working {
        0 => "1 guess for you".to_string(),
        1 => "1 guess for you · 1 arm working".to_string(),
        many => format!("1 guess for you · {many} arms working"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timer_shows_minutes_and_two_digits() {
        assert_eq!(time_left(30), "0:30");
        assert_eq!(time_left(5), "0:05");
    }

    #[test]
    fn one_of_a_thing_has_no_s() {
        assert_eq!(how_sure(1), "1 file. How sure?");
        assert_eq!(files_changed(1), "1 file changed.");
        assert_eq!(for_you(1), "1 guess for you · 1 arm working");
        assert_eq!(for_you(3), "1 guess for you · 3 arms working");
    }
}
