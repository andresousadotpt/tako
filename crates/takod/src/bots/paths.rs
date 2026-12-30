use std::path::{Path, PathBuf};

use tako_platform::sandbox::PathRule;

pub const HOME_PREFIX: &str = "~/";
pub use crate::arms::temp::TMP_SLOT;
pub const WORKTREE_DASHED_SLOT: &str = "{worktree_dashed}";
pub const PREFIX_MARK: char = '*';
pub const DASH: char = '-';

#[derive(Debug, Clone, Copy)]
pub struct Slots<'a> {
    pub home: &'a Path,
    pub tmp: &'a Path,
    pub worktree: &'a Path,
}

pub fn expand(text: &str, slots: &Slots) -> Result<PathBuf, String> {
    let filled = text
        .replace(TMP_SLOT, &slots.tmp.to_string_lossy())
        .replace(WORKTREE_DASHED_SLOT, &dashed(slots.worktree));
    let path = match filled.strip_prefix(HOME_PREFIX) {
        Some(rest) => slots.home.join(rest),
        None => PathBuf::from(&filled),
    };
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(format!(
            "The sandbox path {text:?} needs to start with ~/, /, or {TMP_SLOT}."
        ))
    }
}

pub fn rule(text: &str, slots: &Slots) -> Result<PathRule, String> {
    match text.strip_suffix(PREFIX_MARK) {
        Some(prefix) => expand(prefix, slots).map(PathRule::Prefix),
        None => expand(text, slots).map(PathRule::Folder),
    }
}

pub fn rules(texts: &[String], slots: &Slots) -> Result<Vec<PathRule>, String> {
    texts.iter().map(|text| rule(text, slots)).collect()
}

pub fn dashed(path: &Path) -> String {
    path.to_string_lossy()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                DASH
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots() -> Slots<'static> {
        Slots {
            home: Path::new("/Users/a"),
            tmp: Path::new("/private/var/t/tmp"),
            worktree: Path::new("/Users/a/.tako/worktrees/r_1/s.2"),
        }
    }

    #[test]
    fn a_home_path_starts_at_the_home_folder() {
        assert_eq!(
            expand("~/.claude", &slots()).unwrap(),
            PathBuf::from("/Users/a/.claude")
        );
    }

    #[test]
    fn fills_the_temp_folder() {
        assert_eq!(
            expand("{tmp}/kiro-log", &slots()).unwrap(),
            PathBuf::from("/private/var/t/tmp/kiro-log")
        );
    }

    #[test]
    fn dashes_every_character_that_isnt_a_letter_or_digit() {
        assert_eq!(
            dashed(Path::new("/Users/a/.tako/worktrees/r_1/s.2")),
            "-Users-a--tako-worktrees-r-1-s-2"
        );
    }

    #[test]
    fn fills_the_dashed_worktree() {
        assert_eq!(
            expand("~/.claude/projects/{worktree_dashed}", &slots()).unwrap(),
            PathBuf::from("/Users/a/.claude/projects/-Users-a--tako-worktrees-r-1-s-2")
        );
    }

    #[test]
    fn a_star_makes_a_prefix() {
        assert_eq!(
            rule("~/.claude.json*", &slots()).unwrap(),
            PathRule::Prefix(PathBuf::from("/Users/a/.claude.json"))
        );
        assert_eq!(
            rule("~/.claude", &slots()).unwrap(),
            PathRule::Folder(PathBuf::from("/Users/a/.claude"))
        );
    }

    #[test]
    fn a_relative_path_is_refused() {
        assert!(expand(".codex", &slots()).is_err());
        assert!(expand("$TMPDIR/kiro-log", &slots()).is_err());
    }
}
