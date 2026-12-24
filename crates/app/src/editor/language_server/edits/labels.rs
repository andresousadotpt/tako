use std::path::Path;

use tako_protocol::arm::ArmId;
use tako_protocol::language_server::FixKind;

use super::undo::SetKind;
use crate::editor::edit_sets::disk_steps::Stopped;
use crate::editor::file_store::CantSave;
use crate::editor::formatter::Formatter;
use crate::editor::labels::cant_save;
use crate::editor::language_server::labels::grouped;

pub const NOTHING_CHANGED: &str = "Nothing changed.";
pub const FINDING_FIXES: &str = "Finding quick fixes…";
pub const NO_FIXES_HERE: &str = "No quick fixes here";
pub const DIDNT_APPLY_THE_FIX: &str = "tako didn't apply this fix";
pub const CHANGED_WHILE_THE_FIX_WAS_MADE: &str =
    "The file changed while the fix was made. Press ⌘. to try again.";
pub const THE_FILE_CHANGED: &str = "the file changed in the meantime";
pub const ALREADY_FORMATTED: &str = "Already formatted";
pub const FORMATTING: &str = "Formatting…";
pub const ORGANIZED_THE_IMPORTS: &str = "Organized the imports · ⌘Z undoes it";
pub const ALREADY_ORGANIZED: &str = "Already organized";

pub const TYPESCRIPT_HAS_NO_REFACTORINGS: &str =
    "TypeScript has no refactorings. An arm can do them.";
pub const CANT_RENAME_THIS: &str = "You can't rename this";
pub const RENAME_KEYS: [&str; 2] = ["↵ preview", "esc cancel"];
pub const NEW_NAME_KEYS: [&str; 2] = ["↵ rename", "esc keep this name"];
pub const FINDING_EVERY_USE: &str = "Finding every use…";
pub const THE_FILE_CHANGED_IN_THE_MEANTIME: &str = "The file changed in the meantime.";
pub const APPLY: &str = "Apply";
pub const CANCEL: &str = "Cancel";
pub const TRY_AGAIN: &str = "Try again";
pub const SHOW_IT_WHEN_ITS_DONE: &str = "Show it when it's done";
pub const MAKING_THE_PREVIEW: &str = "Making the preview…";
pub const APPLY_AFTER_ITS_TURN: &str = "You can apply this when its turn ends.";
pub const MAKES_IT_AGAIN: &str = "When it's done, tako makes the change again and shows it here.";
pub const THIS_IS_THE_NEW_CHANGE: &str = "This is the new change. Nothing is written yet.";
pub const NOTHING_CHANGES_YET: &str = "Nothing changes until you pick Apply.";
pub const NOTHING_CHANGES_YET_AND_UNDO: &str =
    "Nothing changes until you pick Apply. ⌘Z takes back the whole rename.";
const EXTRACT: &str = "Extract ";

pub fn works_here(arm: &ArmId) -> String {
    format!("{arm} is working here.")
}

pub fn waiting_for(arm: &ArmId) -> String {
    format!("Waiting for {arm}…")
}

pub fn look_again(file: &str) -> String {
    format!("{file} changed. Look again.")
}

pub fn heading_of(kind: FixKind) -> &'static str {
    match kind {
        FixKind::QuickFix => "Quick fixes",
        FixKind::Refactoring => "Refactorings",
    }
}

pub fn renamed_in_places(places: usize) -> String {
    format!("Renamed in {} · ⌘Z undoes it", counted(places, "place"))
}

pub fn renamed_in_files(files: usize) -> String {
    format!("Renamed in {}", counted(files, "file"))
}

pub fn changed_files(files: usize) -> String {
    format!("Changed {}", counted(files, "file"))
}

pub fn extracted(refactoring: &str) -> Option<String> {
    let into = refactoring.strip_prefix(EXTRACT)?;
    Some(format!("Extracted {into} · ⌘Z undoes it"))
}

pub fn save_it_first_then_rename(file: &Path) -> String {
    format!("{}\nSave it first, then rename.", has_unsaved_text(file))
}

pub fn save_it_first(file: &Path) -> String {
    format!("{} Save it first.", has_unsaved_text(file))
}

fn has_unsaved_text(file: &Path) -> String {
    format!("{} changes too, and has unsaved text.", name_of(file))
}

pub fn cant_undo(kind: SetKind, file: &str) -> String {
    let what = match kind {
        SetKind::Rename => "the rename",
        SetKind::Fix => "this",
    };
    format!("tako can't undo {what}: {file} changed since. Nothing changed.")
}

pub fn cant_change(stopped: &Stopped) -> String {
    cant_save(&name_of(&stopped.path), &stopped.error).to_string()
}

pub fn after_a_stop(stopped: &Stopped) -> String {
    let old_text = match &stopped.error {
        CantSave::StoppedHalfway { old_text_is_in } => Some(format!(
            "The old text is in {old_text_is_in}, in the same folder."
        )),
        _ => None,
    };
    let still_changed = (!stopped.still_changed.is_empty()).then(|| {
        let files = stopped.still_changed.iter().map(|file| name_of(file));
        let files: Vec<String> = files.collect();
        format!("tako can't put these files back: {}.", files.join(", "))
    });
    let trouble: Vec<String> = old_text.into_iter().chain(still_changed).collect();
    if trouble.is_empty() {
        NOTHING_CHANGED.to_string()
    } else {
        trouble.join(" ")
    }
}

pub fn cant_change_in_one_line(stopped: &Stopped) -> String {
    format!("{} {}", cant_change(stopped), after_a_stop(stopped))
}

pub fn counted(count: usize, thing: &str) -> String {
    match count {
        1 => format!("1 {thing}"),
        count => format!("{} {thing}s", grouped(count)),
    }
}

pub fn name_of(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

pub fn formatted(lines: usize) -> String {
    format!("Formatted {} · ⌘Z undoes it", counted(lines, "line"))
}

pub fn cant_format(file: &str, why: &str) -> String {
    format!("tako can't format {file}: {}", why.trim_end_matches('.'))
}

pub fn cant_organize_the_imports(why: &str) -> String {
    let why = why.trim_end_matches('.');
    format!("tako can't organize the imports: {why}")
}

pub fn format_in_the_terminal(formatter: Formatter) -> String {
    format!("{}. Format in the terminal.", formatter.this_repo_uses_it())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_line_says_what_format_did() {
        assert_eq!(formatted(1), "Formatted 1 line · ⌘Z undoes it");
        assert_eq!(formatted(1_204), "Formatted 1,204 lines · ⌘Z undoes it");
        assert_eq!(
            cant_format("retry.rs", "rust-analyzer didn't answer in time."),
            "tako can't format retry.rs: rust-analyzer didn't answer in time"
        );
        assert_eq!(
            format_in_the_terminal(Formatter::Prettier),
            "This repo uses Prettier. Format in the terminal."
        );
    }
}
