use gpui::SharedString;
use tako_protocol::arm::ArmId;

use crate::editor::file_store::{CantOpen, CantSave, WhyNot};
use crate::editor::languages;

pub const EXPAND: &str = "Expand";
pub const COLLAPSE: &str = "Collapse";
pub const READ_ONLY: &str = "Read-only";
pub const OUTSIDE_THE_FOLDERS: &str = "Read-only: outside this session's folders";
pub const PLAIN_MODE: &str = "Plain mode, large file";
const CANT_EDIT: &str = "tako can't edit this file";
const CANT_OPEN: &str = "tako can't open this file";
const CANT_OPEN_A_FOLDER: &str = "tako can't open a folder";
const ONLY_FILES: &str = "The editor opens only files.";
const FOLDER: &str = "Folder";
pub const SHOW_IN_FINDER: &str = "Show in Finder";
pub const OPEN_IN_ANOTHER_APP: &str = "Open in another app";
pub const OPEN_SYSTEM_SETTINGS: &str = "Open System Settings";
pub const CUT: &str = "Cut";
pub const COPY: &str = "Copy";
pub const PASTE: &str = "Paste";
pub const GO_TO_DEFINITION: &str = "Go to definition";
pub const GO_TO_DECLARATION: &str = "Go to declaration";
pub const GO_TO_TYPE_DEFINITION: &str = "Go to type definition";
pub const GO_TO_IMPLEMENTATIONS: &str = "Go to implementations";
pub const FIND_USES: &str = "Find uses";
pub const CALLS: &str = "Calls";
pub const SYMBOLS_IN_THE_FILE: &str = "Symbols in the file";
pub const PROBLEMS_LIST: &str = "Problems list";
pub const NEXT_PROBLEM: &str = "Next problem";
pub const PREVIOUS_PROBLEM: &str = "Previous problem";
pub const COMPLETION: &str = "Completion";
pub const QUICK_FIXES: &str = "Quick fixes and refactorings";
pub const RENAME: &str = "Rename";
pub const UNDO_RENAME: &str = "Undo rename";
pub const UNDO: &str = "Undo";
pub const FORMAT: &str = "Format";
pub const ORGANIZE_IMPORTS: &str = "Organize imports";
pub const INLAY_HINTS: &str = "Inlay hints";
pub const SIGNATURE_HELP: &str = "Signature help";
pub const FOLD: &str = "Fold";
pub const UNFOLD: &str = "Unfold";
pub const NEW_TERMINAL_HERE: &str = "New terminal here";
pub const COMPARE: &str = "Compare";
pub const KEEP_MINE: &str = "Keep mine";
pub const TAKE_THEIRS: &str = "Take theirs";
pub const BACK: &str = "Back";
pub const CLOSE: &str = "Close";
pub const SAVE_IT_AGAIN: &str = "Save it again";
pub const YOU_HAVE_UNSAVED_TEXT: &str = "You have unsaved text.";
pub const DELETED_ON_DISK: &str = "This file was deleted on disk.";
pub const THE_ONLY_COPY: &str = "The text here is the only copy.";
pub const YOURS_NOT_SAVED: &str = "Yours, not saved";
pub const SAVE: &str = "Save";
pub const DONT_SAVE: &str = "Don't save";
pub const YOU_LOSE_WHAT_YOU_TYPED: &str =
    "If you don't save, you lose what you typed since the last save.";
const WHAT_TAKO_EDITS: &str = "tako edits text files in UTF-8, up to 20 MB.";
const YOUR_TEXT_STAYS: &str = "Your text stays here, not saved.";
const TURN_ON_TAKO: &str = "Turn on tako in System Settings › Files and Folders.";
const KILOBYTE: f64 = 1024.;

pub fn place_in_the_text(line: u32, column: u32) -> SharedString {
    format!("Ln {}, Col {}", line + 1, column + 1).into()
}

pub fn file_size(bytes: u64) -> String {
    let kilobytes = bytes as f64 / KILOBYTE;
    let megabytes = kilobytes / KILOBYTE;
    if bytes < KILOBYTE as u64 {
        format!("{bytes} bytes")
    } else if kilobytes.round() < KILOBYTE {
        format!("{kilobytes:.0} KB")
    } else {
        format!("{megabytes:.1} MB")
    }
}

pub fn kind_and_size(kind: &str, size: Option<u64>) -> SharedString {
    let size = size.map(file_size);
    let kind = Some(kind.to_string()).filter(|kind| !kind.is_empty());
    kind.into_iter()
        .chain(size)
        .collect::<Vec<_>>()
        .join(" · ")
        .into()
}

pub fn kind_of(file: &CantOpen) -> String {
    if file.reason == WhyNot::Folder {
        return FOLDER.to_string();
    }
    let language = languages::language_of(&file.path);
    if language != languages::PLAIN_TEXT {
        return language.name.to_string();
    }
    file.path
        .extension()
        .map(|extension| extension.to_string_lossy().to_uppercase())
        .unwrap_or_default()
}

pub fn what_tako_cant_do(reason: &WhyNot) -> &'static str {
    match reason {
        WhyNot::Binary | WhyNot::OtherEncoding | WhyNot::TooBig => CANT_EDIT,
        WhyNot::Folder => CANT_OPEN_A_FOLDER,
        WhyNot::NotAFile
        | WhyNot::NotThere
        | WhyNot::PermissionDenied
        | WhyNot::BlockedByMacOs
        | WhyNot::Failed(_) => CANT_OPEN,
    }
}

pub fn why_not(reason: &WhyNot) -> SharedString {
    let why = match reason {
        WhyNot::Binary => "It isn't text.",
        WhyNot::OtherEncoding => "Its text isn't UTF-8.",
        WhyNot::TooBig => "It's too big.",
        WhyNot::Folder => return ONLY_FILES.into(),
        WhyNot::NotAFile => return format!("It's a pipe or a device. {ONLY_FILES}").into(),
        WhyNot::NotThere => return "It isn't there anymore. It was moved or deleted.".into(),
        WhyNot::PermissionDenied => {
            return "Permission denied. Your Mac account can't read this file.".into();
        }
        WhyNot::BlockedByMacOs => {
            return format!("macOS blocks this folder. {TURN_ON_TAKO}").into();
        }
        WhyNot::Failed(error) => return format!("macOS says: {error}.").into(),
    };
    format!("{why} {WHAT_TAKO_EDITS}").into()
}

pub fn cant_open(path: &str, reason: &WhyNot) -> SharedString {
    format!("tako can't open {path}. {}", why_not(reason)).into()
}

pub fn cant_save(path: &str, error: &CantSave) -> SharedString {
    let why = match error {
        CantSave::ChangedOnDisk => "it changed on disk",
        CantSave::DeletedOnDisk => "it was deleted on disk",
        CantSave::OutsideTheSession => "it's outside this session's folders now",
        CantSave::PermissionDenied => "permission denied",
        CantSave::BlockedByMacOs => "macOS blocks this folder",
        CantSave::StoppedHalfway { .. } => "it stopped halfway",
        CantSave::Failed(error) => error,
    };
    format!("tako can't save {path}: {why}.").into()
}

pub fn after_a_failed_save(error: &CantSave) -> SharedString {
    match error {
        CantSave::BlockedByMacOs => TURN_ON_TAKO.into(),
        CantSave::StoppedHalfway { old_text_is_in } => {
            format!("The old text is in {old_text_is_in}, in the same folder. {YOUR_TEXT_STAYS}")
                .into()
        }
        _ => YOUR_TEXT_STAYS.into(),
    }
}

pub fn changed_on_disk(arm: Option<&ArmId>) -> SharedString {
    match arm {
        Some(arm) => format!("{arm} changed this file.").into(),
        None => "This file changed on disk.".into(),
    }
}

pub fn on_disk(arm: Option<&ArmId>) -> SharedString {
    match arm {
        Some(arm) => format!("On disk, from {arm}").into(),
        None => "On disk".into(),
    }
}

pub fn lines_that_differ(lines: usize) -> SharedString {
    let differ = match lines {
        1 => "1 line differs".to_string(),
        lines => format!("{lines} lines differ"),
    };
    format!("{differ}. Both sides are read-only here.").into()
}

pub fn save_your_text(files: usize) -> String {
    match files {
        1 => "Save your text in 1 file?".to_string(),
        files => format!("Save your text in {files} files?"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_has_a_short_unit() {
        let sizes = [
            (0, "0 bytes"),
            (1_023, "1023 bytes"),
            (49_152, "48 KB"),
            (1_048_575, "1.0 MB"),
            (4_404_019, "4.2 MB"),
        ];
        for (bytes, shown) in sizes {
            assert_eq!(file_size(bytes), shown);
        }
    }

    #[test]
    fn a_failed_save_says_why_and_what_stays() {
        let blocked = CantSave::BlockedByMacOs;
        let title = "tako can't save lib/net.ts: macOS blocks this folder.";
        assert_eq!(cant_save("lib/net.ts", &blocked), title);
        assert_eq!(after_a_failed_save(&blocked), TURN_ON_TAKO);
        let full = CantSave::Failed("no space left on device".to_string());
        let title = "tako can't save lib/net.ts: no space left on device.";
        assert_eq!(cant_save("lib/net.ts", &full), title);
        assert_eq!(after_a_failed_save(&full), YOUR_TEXT_STAYS);
    }

    #[test]
    fn a_change_on_disk_names_the_arm_when_tako_knows_it() {
        let writer = ArmId("Writer".to_string());
        assert_eq!(changed_on_disk(Some(&writer)), "Writer changed this file.");
        assert_eq!(changed_on_disk(None), "This file changed on disk.");
        assert_eq!(on_disk(Some(&writer)), "On disk, from Writer");
        assert_eq!(on_disk(None), "On disk");
    }

    #[test]
    fn compare_counts_the_lines() {
        let one = "1 line differs. Both sides are read-only here.";
        assert_eq!(lines_that_differ(1), one);
        let more = "12 lines differ. Both sides are read-only here.";
        assert_eq!(lines_that_differ(12), more);
    }

    #[test]
    fn a_file_that_cant_open_shows_its_language_or_its_extension() {
        let kind = |path: &str, reason: WhyNot| {
            kind_of(&CantOpen {
                path: path.into(),
                place: None,
                size: None,
                reason,
            })
        };
        assert_eq!(kind("lib/backoff.ts", WhyNot::NotThere), "TypeScript");
        assert_eq!(kind("public/icon.png", WhyNot::Binary), "PNG");
        assert_eq!(kind("bin/tool", WhyNot::Binary), "");
        assert_eq!(kind("src/sync", WhyNot::Folder), "Folder");
    }

    #[test]
    fn a_file_with_no_extension_shows_only_its_size() {
        assert_eq!(kind_and_size("", Some(49_152)), "48 KB");
        assert_eq!(kind_and_size("PNG", Some(49_152)), "PNG · 48 KB");
        assert_eq!(kind_and_size("PNG", None), "PNG");
    }
}
