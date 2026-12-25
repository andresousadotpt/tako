use tako_protocol::language_server::CallDirection;

use crate::editor::language_server::labels::grouped;
use tako_protocol::repo_or_folder::RepoOrFolder;

pub const CALLS_OF: &str = "Calls of";
pub const CALLERS: &str = "Callers";
pub const CALLEES: &str = "Callees";
pub const NO_FUNCTION_HERE: &str = "No function here";
pub const FIND_USES_SHOWS_THEM: &str = "Find uses (⇧F12) shows where it's used.";
pub const THE_CODE_CHANGED: &str = "The code changed. Open Calls again.";
pub const NO_ANSWER: &str = "No answer. Open this level again.";

fn calls(direction: CallDirection) -> &'static str {
    match direction {
        CallDirection::Callers => "callers",
        CallDirection::Callees => "callees",
    }
}

pub fn finding(direction: CallDirection) -> String {
    format!("Finding {}…", calls(direction))
}

pub fn show_when_done(direction: CallDirection) -> String {
    format!("The {} show here when it's done.", calls(direction))
}

pub fn found_none(direction: CallDirection) -> String {
    format!("No {} found", calls(direction))
}

pub fn why_none(direction: CallDirection, name: &str, own: RepoOrFolder) -> String {
    match direction {
        CallDirection::Callers => format!(
            "No code in this {} calls {name}. Find uses (⇧F12) also shows where it's passed on.",
            own.word()
        ),
        CallDirection::Callees => format!("{name} calls no other function."),
    }
}

pub fn cant_find(direction: CallDirection) -> String {
    format!("tako can't find the {}", calls(direction))
}

pub fn isnt_a_function(name: &str) -> String {
    format!("{name} isn't a function")
}

pub fn count(total: usize, shown: usize) -> String {
    if total > shown {
        format!("{} of {}", grouped(shown), grouped(total))
    } else {
        grouped(total)
    }
}

pub fn shows_only(total: usize, shown: usize) -> String {
    format!("Shows {}.", count(total, shown))
}
