use tako_protocol::first_commit::{FirstCommitRow, WhyNotCommitted};
use tako_terminal::visible;

use crate::editor::file_size;

pub const MAKE_IT_A_REPO: &str = "Make it a repo";
pub const SKIP_GIT: &str = "Skip git";
pub const TRY_AGAIN: &str = "Try again";
pub const OWN_WORKTREES: &str =
    "From then on, each arm gets its own worktree, so several can write at the same time.";
pub const FILES: &str = "Files in the first commit";
pub const IN_GITIGNORE: &str = "What you leave out goes in .gitignore.";
pub const SKIP_MEANS: &str =
    "Skip git, and arms go on right in your folder. You can make it a repo later.";
pub const NOTHING_CHANGED: &str = "Your files are as they were.";

pub fn title(folder: &str) -> String {
    format!("Make {folder} a git repo?")
}

pub fn failed_title(folder: &str) -> String {
    format!("tako couldn't make {folder} a git repo")
}

pub fn what_tako_runs(has_git: bool) -> &'static str {
    if has_git {
        "tako makes the first commit."
    } else {
        "tako runs git init and makes the first commit."
    }
}

pub fn no_files(folder: &str) -> String {
    format!("{folder} has no files yet, so the first commit is empty.")
}

pub fn look_again(folder: &str) -> String {
    format!("Something in {folder} changed, so look at the files again.")
}

pub fn row(row: &FirstCommitRow) -> String {
    let path = visible(&row.path);
    if !row.path.ends_with('/') || row.files == 0 {
        return path;
    }
    let files = if row.files == 1 { "file" } else { "files" };
    format!("{path}  ({} {files})", row.files)
}

pub fn why_not(row: &FirstCommitRow) -> Option<String> {
    Some(match row.why_not? {
        WhyNotCommitted::OftenHoldsSecrets => "Often holds secrets".to_string(),
        WhyNotCommitted::TooLarge => file_size(row.bytes).replace(".0 MB", " MB"),
        WhyNotCommitted::RepoOfItsOwn => "A repo of its own".to_string(),
        WhyNotCommitted::CantRead => "tako can't read it".to_string(),
        WhyNotCommitted::MadeByTools => "Made by tools".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(
        path: &str,
        files: u32,
        bytes: u64,
        why_not: Option<WhyNotCommitted>,
    ) -> FirstCommitRow {
        FirstCommitRow {
            path: path.to_string(),
            files,
            bytes,
            why_not,
        }
    }

    #[test]
    fn a_folder_says_how_many_files_it_has() {
        assert_eq!(row(&sample("src/", 4, 1, None)), "src/  (4 files)");
        assert_eq!(row(&sample("src/", 1, 1, None)), "src/  (1 file)");
        assert_eq!(row(&sample("Cargo.toml", 1, 1, None)), "Cargo.toml");
        let made = sample("target/", 0, 0, Some(WhyNotCommitted::MadeByTools));
        assert_eq!(row(&made), "target/");
    }

    #[test]
    fn a_large_file_says_its_size() {
        let large = Some(WhyNotCommitted::TooLarge);
        let large = sample("data/words.bin", 1, 12 * 1024 * 1024, large);
        assert_eq!(why_not(&large).as_deref(), Some("12 MB"));
        assert_eq!(why_not(&sample("a.rs", 1, 1, None)), None);
    }
}
