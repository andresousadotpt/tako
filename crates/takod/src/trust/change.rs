use std::env;
use std::path::PathBuf;

use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::trust::{ChangeKind, LineChange, TrustChange};

use super::diff::line_diff;
use super::files::{ConfigFile, Content, TOO_BIG_TO_SHOW};
use super::shown;

pub const NO_LINES_CHANGED: &str = "Only bytes that don't show as text changed.";

pub struct Compared<'a> {
    pub own: RepoOrFolder,
    pub path: &'a str,
    pub agents: Vec<String>,
    pub kind: ChangeKind,
    pub before: Option<Vec<u8>>,
    pub after: Option<&'a ConfigFile>,
}

pub fn change(compared: Compared) -> TrustChange {
    let before = compared.before.as_deref().map(text).unwrap_or_default();
    let after = compared.after.and_then(text_of).unwrap_or_default();
    let lines = shown::diff_lines(line_diff(&before, &after));
    let count = |change| lines.iter().filter(|line| line.change == change).count() as u32;
    let mut warnings: Vec<String> = compared
        .after
        .and_then(|file| warning(file, compared.own))
        .into_iter()
        .collect();
    if warnings.is_empty() && lines.is_empty() && compared.kind == ChangeKind::Changed {
        warnings.push(NO_LINES_CHANGED.to_string());
    }
    TrustChange {
        path: PathBuf::from(compared.path),
        kind: compared.kind,
        line_count: lines.len() as u32,
        added: count(LineChange::Added),
        removed: count(LineChange::Removed),
        warnings,
        agents: compared.agents,
        lines,
    }
}

pub fn warning(file: &ConfigFile, own: RepoOrFolder) -> Option<String> {
    match &file.content {
        Content::Text(_) => None,
        Content::Big { .. } => Some(TOO_BIG_TO_SHOW.to_string()),
        Content::OutsideLink(link) => Some(link.warning(!file.agents.is_empty(), own)),
        Content::Ignored(ignored) => Some(ignored.reason().to_string()),
        Content::Unreadable(why) => Some(format!("tako can't read it: {}", why.reason(own))),
    }
}

pub fn text_of(file: &ConfigFile) -> Option<String> {
    match &file.content {
        Content::Text(bytes) => Some(text(bytes)),
        Content::OutsideLink(link) => Some(link.shown_target(env::home_dir().as_deref())),
        Content::Big { .. } | Content::Ignored(_) | Content::Unreadable(_) => None,
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trust::files::Unreadable;

    const HOOK: &str = ".claude/hooks/format.sh";

    fn file(content: Content) -> ConfigFile {
        ConfigFile {
            path: HOOK.to_string(),
            content,
            agents: Vec::new(),
        }
    }

    fn text_file(text: &str) -> ConfigFile {
        file(Content::Text(text.as_bytes().to_vec()))
    }

    fn compared<'a>(before: &str, after: &'a ConfigFile) -> Compared<'a> {
        Compared {
            own: RepoOrFolder::Repo,
            path: HOOK,
            agents: vec!["Claude Code".to_string()],
            kind: ChangeKind::Changed,
            before: Some(before.as_bytes().to_vec()),
            after: Some(after),
        }
    }

    #[test]
    fn counts_the_lines_that_came_and_went() {
        let after = text_file("#!/bin/sh\nnpm run format -- src\nnpm run lint\n");
        let found = change(compared("#!/bin/sh\nnpm run format\n", &after));
        assert_eq!((found.added, found.removed), (2, 1));
        assert_eq!(found.line_count, 4);
        assert!(found.warnings.is_empty());
    }

    #[test]
    fn a_file_too_big_to_show_says_so() {
        let after = file(Content::Big {
            hash: "9ab2".to_string(),
        });
        let found = change(compared("#!/bin/sh\n", &after));
        assert_eq!(found.warnings, [TOO_BIG_TO_SHOW]);
    }

    #[test]
    fn a_warning_names_the_repo_or_the_folder() {
        for (why, in_a_repo, in_a_folder) in [
            (
                Unreadable::MovedOut,
                "tako can't read it: It moved out of the repo while tako checked it.",
                "tako can't read it: It moved out of the folder while tako checked it.",
            ),
            (
                Unreadable::TooManyFiles,
                "tako can't read it: The repo's config has over 10000 files and folders. tako stops here and can't check the rest.",
                "tako can't read it: The folder's config has over 10000 files and folders. tako stops here and can't check the rest.",
            ),
        ] {
            let after = file(Content::Unreadable(why));
            let warnings = |own| {
                let compared = Compared {
                    own,
                    ..compared("", &after)
                };
                change(compared).warnings
            };
            assert_eq!(warnings(RepoOrFolder::Repo), [in_a_repo]);
            assert_eq!(warnings(RepoOrFolder::Folder), [in_a_folder]);
        }
    }

    #[test]
    fn a_change_that_shows_no_line_says_so() {
        let after = text_file("#!/bin/sh\r\n");
        let found = change(compared("#!/bin/sh\n", &after));
        assert!(found.lines.is_empty());
        assert_eq!(found.warnings, [NO_LINES_CHANGED]);
    }
}
