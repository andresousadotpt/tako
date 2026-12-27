use crate::labels::with_commas;

pub const LINK: &str = "+ Link folder or repo";
pub const LINK_PROMPT: &str = "Link";
pub const UNLINK: &str = "Unlink";
pub const SEARCH_YOUR_LIBRARY: &str = "Search your library";
pub const NOTHING_LINKED: &str = "No folders linked yet";
pub const WHAT_TO_LINK: &str = "Link docs, specs, or a repo. Arms search them first, then answer.";
pub const ARMS_SEARCH_IT_FIRST: &str =
    "Arms search the library before the web. Notes are separate: they live on the Notes page.";
pub const STOPPED: &str = "stopped";
pub const SEARCH_STILL_FINDS: &str = "Search still finds what tako indexed before.";
pub const SHOW_IN_FINDER: &str = "Show in Finder";
pub const PICK_ANOTHER_FOLDER: &str = "Pick another folder";
pub const SEARCH_FAILED: &str = "The search failed";
pub const REBUILD_IS_IN_PRIVACY: &str =
    "tako can't read its index. Rebuild is in Privacy and data.";

pub fn indexed(files: u64) -> String {
    match files {
        1 => "1 file · indexed".to_string(),
        files => format!("{} files · indexed", with_commas(files as usize)),
    }
}

pub fn indexing(done: f32) -> String {
    format!("indexing {:.0}%", (done * 100.).floor())
}

pub fn folders_stopped(count: usize) -> String {
    match count {
        1 => "1 folder stopped".to_string(),
        count => format!("{count} folders stopped"),
    }
}

pub fn nothing_matches(query: &str) -> String {
    format!("Nothing in your library matches \"{query}\".")
}

pub fn still_indexing(folders: &[&str]) -> Option<String> {
    match folders {
        [] => None,
        [one] => Some(format!("{one} is still indexing.")),
        [first @ .., last] => Some(format!(
            "{} and {last} are still indexing.",
            first.join(", ")
        )),
    }
}

pub fn cant_link(folder: &str) -> String {
    format!("tako can't link {folder}")
}

pub fn cant_open_the_picker(reason: &str) -> String {
    format!("tako can't show the folder picker: {reason}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folders_that_still_index_read_as_a_sentence() {
        assert_eq!(still_indexing(&[]), None);
        assert_eq!(
            still_indexing(&["specs"]).as_deref(),
            Some("specs is still indexing.")
        );
        assert_eq!(
            still_indexing(&["api", "web", "specs"]).as_deref(),
            Some("api, web and specs are still indexing.")
        );
    }

    #[test]
    fn a_long_count_has_commas() {
        assert_eq!(indexed(412), "412 files · indexed");
        assert_eq!(indexed(2914), "2,914 files · indexed");
        assert_eq!(indexed(1_002_003), "1,002,003 files · indexed");
    }

    #[test]
    fn a_folder_shows_100_percent_only_when_it_is_done() {
        assert_eq!(indexing(0.999), "indexing 99%");
        assert_eq!(indexing(0.64), "indexing 64%");
    }
}
