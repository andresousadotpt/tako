use std::path::{Path, PathBuf};

use tako_protocol::RpcError;
use tako_protocol::language_server::{CantEditReason, EditAction};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CantEdit {
    NotAllowed {
        why: NotAllowed,
        path: PathBuf,
        files: usize,
    },
    Overlap(PathBuf),
    Changed(PathBuf),
    NotInTheText,
    TooBig,
    TooManyFiles,
    OutOfOrder,
    NeedsACommand,
    Refused(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAllowed {
    OutsideTheWorktree,
    IgnoredByGit,
    ProgramFile,
    Deletes,
    RenamesAFolder,
    Replaces,
    NotAText,
}

impl CantEdit {
    pub fn error(
        self,
        action: &EditAction,
        asked: &Path,
        shown: impl Fn(&Path) -> PathBuf,
    ) -> RpcError {
        let reason = match &self {
            CantEdit::NotAllowed {
                why: NotAllowed::OutsideTheWorktree,
                ..
            } => CantEditReason::OutsideWorktree,
            CantEdit::Overlap(_) => CantEditReason::Overlap,
            CantEdit::Changed(_) => CantEditReason::Changed,
            _ => CantEditReason::Refused,
        };
        let path = match &self {
            CantEdit::NotAllowed { path, .. }
            | CantEdit::Overlap(path)
            | CantEdit::Changed(path) => path,
            _ => asked,
        };
        RpcError::cant_make_edit(reason, &shown(path), self.message(action))
    }

    fn message(&self, action: &EditAction) -> String {
        let is_rename = matches!(action, EditAction::Rename { .. });
        let text = match self {
            CantEdit::NotAllowed { why, files, .. } if is_rename => {
                return format!(
                    "This rename also {}. tako can't do that.",
                    why.said_of(*files)
                );
            }
            CantEdit::NotAllowed { why, files, .. } => {
                return format!("It {}.", why.said_of(*files));
            }
            CantEdit::Refused(message) => message,
            CantEdit::Overlap(_) => "Two of its changes overlap.",
            CantEdit::Changed(_) => "The file changed in the meantime.",
            CantEdit::NotInTheText => "It changes a line that isn't in the file.",
            CantEdit::TooBig => "The file would get too big.",
            CantEdit::TooManyFiles => "It changes too many files.",
            CantEdit::OutOfOrder => "It changes a file again after it renames it.",
            CantEdit::NeedsACommand => "It needs a command from the language server.",
        };
        text.to_string()
    }
}

impl NotAllowed {
    fn said_of(self, files: usize) -> String {
        let some = if files == 1 {
            "a file".to_string()
        } else {
            format!("{files} files")
        };
        match self {
            NotAllowed::OutsideTheWorktree => format!("changes {some} outside this worktree"),
            NotAllowed::IgnoredByGit => format!("changes {some} that git ignores"),
            NotAllowed::ProgramFile if files == 1 => "changes a program file".to_string(),
            NotAllowed::ProgramFile => format!("changes {files} program files"),
            NotAllowed::Deletes => format!("deletes {some}"),
            NotAllowed::RenamesAFolder => "renames a folder".to_string(),
            NotAllowed::Replaces => "replaces a file that is there".to_string(),
            NotAllowed::NotAText => format!("changes {some} that tako can't edit"),
        }
    }
}
