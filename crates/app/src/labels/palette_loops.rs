use tako_terminal::visible;

pub const LOOPS: &str = "Loops";
pub const AUTO: &str = "Auto";
pub const TAKO_PICKS: &str = "tako picks a loop for your task";
pub const READING: &str = "Reading your loops…";
pub const SEARCH: &str = "Search your loops…";
pub const TYPE_WHAT_TO_DO: &str = "Type what to do";
pub const CHANGE_LOOP: &str = "Tab change loop";
pub const CHANGE_FOLDER: &str = "Tab change folder";
pub const SAME_TASK_URGENT: &str = "Same task, urgent: just fix it, learn later";
pub const URGENT_KEYS: &str = "⌘↵";

pub fn loop_for(task: &str) -> String {
    format!("Loop for “{task}”")
}

pub fn no_loop_is_named(name: &str) -> String {
    format!("No loop is named “{}”.", visible(name))
}

pub fn no_loop_matches(query: &str) -> String {
    format!("No loop matches “{query}”")
}

pub fn cant_read(why: &str) -> String {
    format!("tako can't read your loops: {}", visible(why))
}
