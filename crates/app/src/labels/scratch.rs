use std::path::Path;

use tako_protocol::session::SessionInfo;
use tako_terminal::visible;

use crate::sessions::folder_name;

pub const NO_FOLDER: &str = "No folder";
pub const JUST_ASK: &str = "Just ask or learn";
pub const HAS_NO_FOLDER: &str = "This session has no folder. You can add one any time.";
pub const SCRATCH_FOLDER: &str = "Scratch folder";
pub const THE_SCRATCH_FOLDER: &str = "the scratch folder";
pub const THE_SCRATCH_FOLDER_AT_THE_START: &str = "The scratch folder";
pub const IN_THE_SCRATCH_FOLDER: &str = "In this session's scratch folder";
pub const EXAMPLES_SHOW_HERE: &str = "When an arm writes an example, it shows here.";
pub const STAYS: &str = "The scratch folder stays until you delete the session.";

pub fn is_in_this_session(folder: &Path) -> String {
    let name = visible(&folder_name(folder));
    format!("{name} is in this session now. New arms work there.")
}

pub fn name_in_a_sentence(folder: &Path, info: Option<&SessionInfo>) -> String {
    if info.is_some_and(|info| info.is_scratch(folder)) {
        THE_SCRATCH_FOLDER.to_string()
    } else {
        folder_name(folder)
    }
}

pub fn has_files(count: usize) -> String {
    if count == 1 {
        "Its 1 file is only in tako's scratch folder. You lose it.".to_string()
    } else {
        format!("Its {count} files are only in tako's scratch folder. You lose them.")
    }
}

pub fn new_file(lines: u32) -> String {
    match lines {
        0 => "new".to_string(),
        1 => "new · 1 line".to_string(),
        _ => format!("new · {} lines", super::thousands(lines)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_says_how_long_it_is() {
        assert_eq!(new_file(0), "new");
        assert_eq!(new_file(1), "new · 1 line");
        assert_eq!(new_file(38), "new · 38 lines");
    }

    #[test]
    fn says_which_files_you_lose() {
        assert_eq!(
            has_files(1),
            "Its 1 file is only in tako's scratch folder. You lose it."
        );
        assert_eq!(
            has_files(2),
            "Its 2 files are only in tako's scratch folder. You lose them."
        );
    }

    #[test]
    fn a_folder_you_add_goes_by_its_name() {
        assert_eq!(
            is_in_this_session(Path::new("/Users/example/code/sync-service")),
            "sync-service is in this session now. New arms work there."
        );
    }
}
