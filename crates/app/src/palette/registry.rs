use gpui::Action;
use gpui_kit_assets::IconName;
use tako_protocol::agent::PermissionMode;

use crate::{appearance, session_header, shell, workspace};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Always,
    SessionOpen,
    ArmRunning,
    ModeOffered(PermissionMode),
}

pub struct PaletteAction {
    pub name: &'static str,
    pub keywords: &'static [&'static str],
    pub icon: IconName,
    pub when: When,
    pub action: fn() -> Box<dyn Action>,
}

const LISTS: [&[PaletteAction]; 4] = [
    workspace::PALETTE_ACTIONS,
    session_header::PALETTE_ACTIONS,
    appearance::PALETTE_ACTIONS,
    shell::PALETTE_ACTIONS,
];

pub fn actions() -> impl Iterator<Item = &'static PaletteAction> {
    LISTS.into_iter().flatten()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Now {
    pub session_open: bool,
    pub arm_running: bool,
    pub modes: Vec<PermissionMode>,
}

impl When {
    pub fn is_now(self, now: &Now) -> bool {
        match self {
            When::Always => true,
            When::SessionOpen => now.session_open,
            When::ArmRunning => now.session_open && now.arm_running,
            When::ModeOffered(mode) => now.session_open && now.modes.contains(&mode),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use gpui::TestAppContext;

    use super::*;

    const LEFT_OUT: [&str; 1] = ["tako::ToggleCommandPalette"];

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

    #[test]
    fn a_session_action_needs_a_session() {
        let home = Now::default();
        let session = Now {
            session_open: true,
            arm_running: false,
            modes: vec![PermissionMode::Ask],
        };
        assert!(When::Always.is_now(&home));
        assert!(!When::SessionOpen.is_now(&home));
        assert!(When::SessionOpen.is_now(&session));
        assert!(!When::ArmRunning.is_now(&session));
        assert!(When::ModeOffered(PermissionMode::Ask).is_now(&session));
        assert!(!When::ModeOffered(PermissionMode::FullAccess).is_now(&session));
    }
}
