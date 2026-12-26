use gpui::Action;
use gpui_kit_assets::IconName;
use tako_protocol::agent::PermissionMode;
use tako_protocol::repo_or_folder::RepoOrFolder;

use crate::delete_session::question::STOP_ITS_ARMS_FIRST;
use crate::editor::formatter::Formatter;
use crate::editor::palette_actions as editor;
use crate::open_in_terminal::labels::START_AN_ARM_FIRST;
use crate::palette::{symbol_search, text_search};
use crate::{appearance, delete_session, labels, session_header, shell, workspace};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Always,
    AWindowIsOpen,
    HasFilesToSearch,
    TakesAFolder,
    HasAnArm,
    ArmRunning,
    NoArmWorks,
    ModeOffered(PermissionMode),
    OnCode,
    OnCodeIn(RepoOrFolder),
    OnRustCode,
    InAFileWithSymbols,
    OnABlockToFold,
    OnAFoldedBlock,
    WhereProblemsShow,
    WhereNamesComplete,
    WhereFormatFits,
    InATypescriptFile,
    AfterARename,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenCode {
    pub is_rust: bool,
    pub a_server_answers: bool,
    pub has_symbols: bool,
    pub can_fold: bool,
    pub can_unfold: bool,
    pub lists_problems: bool,
    pub completion_is_off: bool,
    pub another_formatter: Option<Formatter>,
    pub can_undo_a_rename: bool,
}

pub struct PaletteAction {
    pub name: &'static str,
    pub keywords: &'static [&'static str],
    pub icon: IconName,
    pub when: When,
    pub action: fn() -> Box<dyn Action>,
}

const LISTS: [&[PaletteAction]; 8] = [
    workspace::PALETTE_ACTIONS,
    session_header::PALETTE_ACTIONS,
    delete_session::PALETTE_ACTIONS,
    editor::PALETTE_ACTIONS,
    symbol_search::PALETTE_ACTIONS,
    text_search::PALETTE_ACTIONS,
    appearance::PALETTE_ACTIONS,
    shell::PALETTE_ACTIONS,
];

pub fn actions() -> impl Iterator<Item = &'static PaletteAction> {
    LISTS.into_iter().flatten()
}

pub fn actions_to_list(now: &Now) -> impl Iterator<Item = &'static PaletteAction> {
    let has_a_window = now.window_open;
    let is_in_rust = now.open_code.is_some_and(|code| code.is_rust);
    actions().filter(move |action| match action.when {
        When::AWindowIsOpen => has_a_window,
        When::InATypescriptFile => !is_in_rust,
        When::OnCodeIn(own) => own == now.own,
        _ => true,
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Now {
    pub linked: bool,
    pub window_open: bool,
    pub on_new_session_page: bool,
    pub session_open: bool,
    pub own: RepoOrFolder,
    pub has_files_to_search: bool,
    pub has_an_arm: bool,
    pub arm_running: bool,
    pub arm_works: bool,
    pub modes: Vec<PermissionMode>,
    pub why_no_mode: String,
    pub open_code: Option<OpenCode>,
}

impl OpenCode {
    fn blocked(self, when: When) -> Option<&'static str> {
        let (can_run, reason) = match when {
            When::InAFileWithSymbols => (self.has_symbols, labels::ONLY_WHERE_TAKO_LISTS_SYMBOLS),
            When::OnABlockToFold => (self.can_fold, labels::NOTHING_TO_FOLD),
            When::OnAFoldedBlock => (self.can_unfold, labels::NOTHING_TO_UNFOLD),
            When::WhereProblemsShow => (self.lists_problems, labels::NO_LANGUAGE_SERVER_IS_RUNNING),
            When::WhereNamesComplete if self.completion_is_off => {
                (false, labels::COMPLETION_IS_OFF)
            }
            When::WhereFormatFits if let Some(another) = self.another_formatter => {
                (false, another.this_repo_uses_it())
            }
            When::AfterARename => (self.can_undo_a_rename, labels::NO_RENAME_TO_UNDO),
            When::OnRustCode if !self.is_rust => (false, labels::ONLY_IN_A_RUST_FILE),
            _ => (self.a_server_answers, labels::NO_LANGUAGE_SERVER_IS_RUNNING),
        };
        (!can_run).then_some(reason)
    }
}

impl When {
    pub fn is_now(self, now: &Now) -> bool {
        self.blocked(now).is_none()
    }

    pub fn blocked(self, now: &Now) -> Option<String> {
        let needs_no_session = matches!(self, When::Always | When::AWindowIsOpen)
            || (self == When::TakesAFolder && now.on_new_session_page);
        if needs_no_session {
            return None;
        }
        if !now.linked {
            return Some(labels::WAITING_FOR_TAKOD.to_string());
        }
        if self == When::HasFilesToSearch && now.has_files_to_search {
            return None;
        }
        if !now.session_open || self == When::HasFilesToSearch {
            return Some(labels::OPEN_A_SESSION_FIRST.to_string());
        }
        match self {
            When::HasAnArm if !now.has_an_arm => Some(START_AN_ARM_FIRST.to_string()),
            When::ArmRunning if !now.arm_running => Some(labels::NO_ARM_IS_RUNNING.to_string()),
            When::NoArmWorks if now.arm_works => Some(STOP_ITS_ARMS_FIRST.to_string()),
            When::ModeOffered(mode) if !now.modes.contains(&mode) => Some(now.why_no_mode.clone()),
            When::OnCode
            | When::OnCodeIn(_)
            | When::OnRustCode
            | When::InAFileWithSymbols
            | When::OnABlockToFold
            | When::OnAFoldedBlock
            | When::WhereProblemsShow
            | When::WhereNamesComplete
            | When::WhereFormatFits
            | When::InATypescriptFile
            | When::AfterARename => match now.open_code {
                Some(code) => code.blocked(self).map(str::to_string),
                None => Some(labels::OPEN_A_FILE_FIRST.to_string()),
            },
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use gpui::TestAppContext;

    use super::*;

    const LEFT_OUT: [&str; 9] = [
        "tako::ApplyTheEdits",
        "tako::CancelTheEdits",
        "tako::ClearTerminal",
        "tako::CopyFromTerminal",
        "tako::GoBackAFile",
        "tako::OpenSettings",
        "tako::PasteIntoTerminal",
        "tako::SaveFile",
        "tako::ToggleCommandPalette",
    ];

    #[gpui::test]
    fn every_tako_action_is_in_the_palette_or_left_out_by_name(cx: &mut TestAppContext) {
        let listed: HashSet<&str> = actions().map(|entry| (entry.action)().name()).collect();
        let decided: BTreeSet<&str> = listed.into_iter().chain(LEFT_OUT).collect();
        let registered: BTreeSet<&str> = cx.update(|cx| {
            cx.all_action_names()
                .iter()
                .copied()
                .filter(|name| name.starts_with("tako::"))
                .collect()
        });
        assert_eq!(registered, decided);
    }

    #[test]
    fn each_palette_action_has_its_own_name() {
        let names: HashSet<&str> = actions().map(|entry| entry.name).collect();
        assert_eq!(names.len(), actions().count());
    }

    const NEEDS_A_SESSION: [When; 16] = [
        When::TakesAFolder,
        When::HasAnArm,
        When::ArmRunning,
        When::NoArmWorks,
        When::ModeOffered(PermissionMode::Ask),
        When::OnCode,
        When::OnCodeIn(RepoOrFolder::Repo),
        When::OnRustCode,
        When::InAFileWithSymbols,
        When::OnABlockToFold,
        When::OnAFoldedBlock,
        When::WhereProblemsShow,
        When::WhereNamesComplete,
        When::WhereFormatFits,
        When::InATypescriptFile,
        When::AfterARename,
    ];

    const RUST_CODE: OpenCode = OpenCode {
        is_rust: true,
        a_server_answers: true,
        has_symbols: true,
        can_fold: true,
        can_unfold: true,
        lists_problems: true,
        completion_is_off: false,
        another_formatter: None,
        can_undo_a_rename: true,
    };

    fn in_a_session() -> Now {
        Now {
            linked: true,
            session_open: true,
            has_an_arm: true,
            arm_running: true,
            modes: vec![PermissionMode::Ask],
            why_no_mode: "Claude Code doesn't offer it".to_string(),
            open_code: Some(RUST_CODE),
            ..Now::default()
        }
    }

    fn reason(when: When, now: &Now) -> Option<String> {
        when.blocked(now)
    }

    #[test]
    fn every_action_can_run_in_a_session_with_an_idle_arm() {
        for when in NEEDS_A_SESSION {
            assert_eq!(reason(when, &in_a_session()), None, "{when:?}");
        }
    }

    #[test]
    fn with_no_session_an_action_that_needs_one_says_so() {
        let now = Now {
            session_open: false,
            ..in_a_session()
        };
        assert_eq!(reason(When::Always, &now), None);
        for when in NEEDS_A_SESSION {
            let shown = reason(when, &now);
            assert_eq!(shown.as_deref(), Some("Open a session first"), "{when:?}");
        }
    }

    #[test]
    fn with_takod_down_an_action_that_needs_a_session_waits() {
        for session_open in [true, false] {
            let now = Now {
                linked: false,
                session_open,
                ..in_a_session()
            };
            assert_eq!(reason(When::Always, &now), None);
            for when in NEEDS_A_SESSION {
                let shown = reason(when, &now);
                assert_eq!(shown.as_deref(), Some("Waiting for takod…"), "{when:?}");
            }
        }
    }

    #[test]
    fn the_new_session_page_takes_a_folder_with_no_session() {
        let now = Now {
            on_new_session_page: true,
            ..Now::default()
        };
        assert_eq!(reason(When::TakesAFolder, &now), None);
        assert!(reason(When::ArmRunning, &now).is_some());
    }

    #[test]
    fn open_in_terminal_needs_an_arm() {
        let now = Now {
            has_an_arm: false,
            ..in_a_session()
        };
        let shown = reason(When::HasAnArm, &now);
        assert_eq!(shown.as_deref(), Some("Start an arm first"));
    }

    #[test]
    fn stop_all_needs_a_running_arm() {
        let now = Now {
            arm_running: false,
            ..in_a_session()
        };
        let shown = reason(When::ArmRunning, &now);
        assert_eq!(shown.as_deref(), Some("No arm is running"));
    }

    #[test]
    fn delete_session_is_blocked_while_an_arm_works() {
        let now = Now {
            arm_works: true,
            ..in_a_session()
        };
        let shown = reason(When::NoArmWorks, &now);
        assert_eq!(shown.as_deref(), Some("Stop its arms first"));
        assert_eq!(reason(When::TakesAFolder, &now), None);
    }

    #[test]
    fn symbols_name_the_repo_or_the_folder_of_the_session() {
        let listed = |own| -> Vec<&str> {
            let now = Now {
                own,
                ..in_a_session()
            };
            let names = actions_to_list(&now).map(|action| action.name);
            names
                .filter(|name| name.starts_with("Symbols in the "))
                .collect()
        };
        assert_eq!(
            listed(RepoOrFolder::Repo),
            ["Symbols in the file", "Symbols in the repo"]
        );
        assert_eq!(
            listed(RepoOrFolder::Folder),
            ["Symbols in the file", "Symbols in the folder"]
        );
    }

    #[test]
    fn an_action_on_code_needs_an_open_file_and_a_server() {
        let with = |open_code| Now {
            open_code,
            ..in_a_session()
        };
        let code = |is_rust, a_server_answers| {
            with(Some(OpenCode {
                is_rust,
                a_server_answers,
                ..RUST_CODE
            }))
        };
        let shown = |when, now: Now| reason(when, &now);
        for when in [When::OnCode, When::OnRustCode, When::WhereNamesComplete] {
            assert_eq!(
                shown(when, with(None)).as_deref(),
                Some("Open a file first")
            );
            assert_eq!(
                shown(when, code(true, false)).as_deref(),
                Some("No language server is running")
            );
        }
        assert_eq!(shown(When::OnCode, code(false, true)), None);
        assert_eq!(
            shown(When::OnRustCode, code(false, true)).as_deref(),
            Some("Only in a Rust file")
        );
    }

    #[test]
    fn an_action_that_needs_no_server_says_what_is_missing() {
        let nothing = OpenCode {
            is_rust: false,
            a_server_answers: false,
            has_symbols: false,
            can_fold: false,
            can_unfold: false,
            lists_problems: false,
            completion_is_off: true,
            another_formatter: None,
            can_undo_a_rename: false,
        };
        let shown = |when, open_code| {
            let now = Now {
                open_code,
                ..in_a_session()
            };
            reason(when, &now)
        };
        for (when, missing) in [
            (
                When::InAFileWithSymbols,
                "Only in a Rust, TypeScript, or JavaScript file",
            ),
            (When::OnABlockToFold, "Nothing to fold here"),
            (When::OnAFoldedBlock, "Nothing to unfold here"),
            (When::WhereProblemsShow, "No language server is running"),
            (When::WhereNamesComplete, "Completion is off"),
        ] {
            assert_eq!(shown(when, None).as_deref(), Some("Open a file first"));
            assert_eq!(shown(when, Some(nothing)).as_deref(), Some(missing));
        }
        let with_no_server = OpenCode {
            a_server_answers: false,
            ..RUST_CODE
        };
        for when in [
            When::InAFileWithSymbols,
            When::OnABlockToFold,
            When::OnAFoldedBlock,
            When::WhereProblemsShow,
        ] {
            assert_eq!(shown(when, Some(with_no_server)), None);
        }
    }

    #[test]
    fn a_mode_nobody_offers_says_who_refuses() {
        let shown = reason(When::ModeOffered(PermissionMode::ReadOnly), &in_a_session());
        assert_eq!(shown.as_deref(), Some("Claude Code doesn't offer it"));
    }
}
