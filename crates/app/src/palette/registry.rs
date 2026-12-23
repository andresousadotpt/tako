use gpui::Action;
use gpui_kit_assets::IconName;
use tako_protocol::agent::PermissionMode;

use crate::delete_session::question::STOP_ITS_ARMS_FIRST;
use crate::open_in_terminal::labels::START_AN_ARM_FIRST;
use crate::{appearance, delete_session, labels, session_header, shell, workspace};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Always,
    TakesAFolder,
    HasAnArm,
    ArmRunning,
    NoArmWorks,
    ModeOffered(PermissionMode),
}

pub struct PaletteAction {
    pub name: &'static str,
    pub keywords: &'static [&'static str],
    pub icon: IconName,
    pub when: When,
    pub action: fn() -> Box<dyn Action>,
}

const LISTS: [&[PaletteAction]; 5] = [
    workspace::PALETTE_ACTIONS,
    session_header::PALETTE_ACTIONS,
    delete_session::PALETTE_ACTIONS,
    appearance::PALETTE_ACTIONS,
    shell::PALETTE_ACTIONS,
];

pub fn actions() -> impl Iterator<Item = &'static PaletteAction> {
    LISTS.into_iter().flatten()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Now {
    pub linked: bool,
    pub on_new_session_page: bool,
    pub session_open: bool,
    pub has_an_arm: bool,
    pub arm_running: bool,
    pub arm_works: bool,
    pub modes: Vec<PermissionMode>,
    pub why_no_mode: String,
}

impl When {
    pub fn is_now(self, now: &Now) -> bool {
        self.blocked(now).is_none()
    }

    pub fn blocked(self, now: &Now) -> Option<String> {
        let needs_no_session =
            self == When::Always || (self == When::TakesAFolder && now.on_new_session_page);
        if needs_no_session {
            return None;
        }
        if !now.linked {
            return Some(labels::WAITING_FOR_TAKOD.to_string());
        }
        if !now.session_open {
            return Some(labels::OPEN_A_SESSION_FIRST.to_string());
        }
        match self {
            When::HasAnArm if !now.has_an_arm => Some(START_AN_ARM_FIRST.to_string()),
            When::ArmRunning if !now.arm_running => Some(labels::NO_ARM_IS_RUNNING.to_string()),
            When::NoArmWorks if now.arm_works => Some(STOP_ITS_ARMS_FIRST.to_string()),
            When::ModeOffered(mode) if !now.modes.contains(&mode) => Some(now.why_no_mode.clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use gpui::TestAppContext;

    use super::*;

    const LEFT_OUT: [&str; 11] = [
        "tako::ClearTerminal",
        "tako::CopyFromTerminal",
        "tako::FindUses",
        "tako::GoBackAFile",
        "tako::GoToDeclaration",
        "tako::GoToDefinition",
        "tako::GoToImplementations",
        "tako::GoToTypeDefinition",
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

    const NEEDS_A_SESSION: [When; 5] = [
        When::TakesAFolder,
        When::HasAnArm,
        When::ArmRunning,
        When::NoArmWorks,
        When::ModeOffered(PermissionMode::Ask),
    ];

    fn in_a_session() -> Now {
        Now {
            linked: true,
            session_open: true,
            has_an_arm: true,
            arm_running: true,
            modes: vec![PermissionMode::Ask],
            why_no_mode: "Claude Code doesn't offer it".to_string(),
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
    fn a_mode_nobody_offers_says_who_refuses() {
        let shown = reason(When::ModeOffered(PermissionMode::ReadOnly), &in_a_session());
        assert_eq!(shown.as_deref(), Some("Claude Code doesn't offer it"));
    }
}
