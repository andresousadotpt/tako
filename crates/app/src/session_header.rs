use std::path::Path;

use gpui::{
    Anchor, AnyElement, App, Div, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::popover::Popover;
use gpui_component::{ActiveTheme, Disableable, Sizable};
use gpui_kit_assets::IconName;
use tako_protocol::agent::PermissionMode;
use tako_protocol::session::SessionArm;

use crate::actions::{AddFolder, OpenInTerminal, SetMode, StopSessionArms};
use crate::labels;
use crate::open_in_terminal::labels::OPEN_IN_TERMINAL;
use crate::palette::registry::{PaletteAction, When};
use crate::parts::repo_badge::{badge_chip, folder_chip};
use crate::session_view::SessionView;
use crate::sidebar;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const ADD_FOLDER_ID: &str = "add-folder";
pub const STOP_ALL_ID: &str = "stop-all";
pub const STOP_ALL_CONFIRM_ID: &str = "stop-all-confirm";
pub const HEADER_ERROR_ID: &str = "header-error";

pub const PALETTE_ACTIONS: &[PaletteAction] = &[
    PaletteAction {
        name: "Add a folder",
        keywords: &["repo"],
        icon: IconName::Plus,
        when: When::TakesAFolder,
        action: || Box::new(AddFolder),
    },
    PaletteAction {
        name: "Set mode: Read only",
        keywords: &["permissions"],
        icon: IconName::Zap,
        when: When::ModeOffered(PermissionMode::ReadOnly),
        action: || Box::new(SetMode(PermissionMode::ReadOnly)),
    },
    PaletteAction {
        name: "Set mode: Ask",
        keywords: &["permissions"],
        icon: IconName::Zap,
        when: When::ModeOffered(PermissionMode::Ask),
        action: || Box::new(SetMode(PermissionMode::Ask)),
    },
    PaletteAction {
        name: "Set mode: Accept edits",
        keywords: &["permissions"],
        icon: IconName::Zap,
        when: When::ModeOffered(PermissionMode::AcceptEdits),
        action: || Box::new(SetMode(PermissionMode::AcceptEdits)),
    },
    PaletteAction {
        name: "Set mode: Auto review",
        keywords: &["permissions"],
        icon: IconName::Zap,
        when: When::ModeOffered(PermissionMode::AutoReview),
        action: || Box::new(SetMode(PermissionMode::AutoReview)),
    },
    PaletteAction {
        name: "Set mode: Full access",
        keywords: &["permissions"],
        icon: IconName::Zap,
        when: When::ModeOffered(PermissionMode::FullAccess),
        action: || Box::new(SetMode(PermissionMode::FullAccess)),
    },
    PaletteAction {
        name: OPEN_IN_TERMINAL,
        keywords: &["cli", "attach"],
        icon: IconName::ArrowRight,
        when: When::HasAnArm,
        action: || Box::new(OpenInTerminal),
    },
    PaletteAction {
        name: "Stop all arms in this session",
        keywords: &["cancel"],
        icon: IconName::Square,
        when: When::ArmRunning,
        action: || Box::new(StopSessionArms),
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopAll {
    pub arms: usize,
    pub asks: bool,
    pub busy: bool,
}

impl StopAll {
    pub fn of(arms: &[SessionArm], busy: bool) -> StopAll {
        StopAll {
            arms: arms.iter().filter(|arm| arm.state.is_live()).count(),
            asks: arms.iter().any(|arm| arm.in_turn),
            busy,
        }
    }

    pub fn is_off(self) -> bool {
        self.arms == 0 || self.busy
    }
}

pub fn folder_badge_id(name: &str) -> String {
    format!("folder-{name}")
}

pub fn top_bar(title: impl Into<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(48.))
        .pl_5()
        .pr_4()
        .border_b_1()
        .border_color(hsla(palette.border))
        .child(
            div()
                .mr_1()
                .text_role(TextRole::Heading, cx)
                .text_color(hsla(palette.text))
                .child(title.into()),
        )
}

pub fn drag_space() -> impl IntoElement {
    div()
        .id("top-bar-drag")
        .flex_1()
        .h_full()
        .on_mouse_down(MouseButton::Left, sidebar::move_window)
}

pub fn folder_badge(
    folder: &Path,
    branch: Option<&String>,
    is_narrow: bool,
    cx: &App,
) -> impl IntoElement {
    let name = folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let selector = folder_badge_id(&name);
    let folder = folder.display().to_string();
    let chip = if is_narrow {
        badge_chip(&folder, cx)
    } else {
        folder_chip(
            &folder,
            branch.map(|branch| labels::branch(branch).into()),
            cx,
        )
    };
    chip.debug_selector(move || selector)
}

pub fn add_folder_button(
    busy: bool,
    on_add: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let chip = div()
        .id(ADD_FOLDER_ID)
        .debug_selector(|| ADD_FOLDER_ID.to_string())
        .flex()
        .flex_none()
        .items_center()
        .h(px(22.))
        .px_2()
        .rounded(px(6.))
        .border_1()
        .border_dashed()
        .border_color(hsla(palette.border_strong))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.muted))
        .child(labels::ADD_FOLDER);
    if busy {
        return chip.text_color(hsla(palette.faint));
    }
    chip.cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(move |_, window, cx| on_add(window, cx))
}

pub fn stop_all_button(
    stop_all: StopAll,
    asking: bool,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> AnyElement {
    let palette = cx.palette();
    let button = Button::new(STOP_ALL_ID)
        .debug_selector(|| STOP_ALL_ID.to_string())
        .outline()
        .xsmall()
        .h(px(29.))
        .px_3()
        .rounded(px(6.))
        .border_color(hsla(palette.border))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.text_soft))
        .label(labels::STOP_ALL)
        .disabled(stop_all.is_off());
    if stop_all.is_off() || !stop_all.asks {
        return button
            .on_click(move |_, _, cx| stop_every_arm(&view, cx))
            .into_any_element();
    }
    let asker = view.clone();
    Popover::new("stop-all-popover")
        .open(asking)
        .on_open_change(move |open, _, cx| {
            asker
                .update(cx, |view, cx| view.set_asking_to_stop_all(*open, cx))
                .ok();
        })
        .anchor(Anchor::TopRight)
        .trigger(button)
        .content(move |_, _, cx| {
            let popover = cx.entity();
            let view = view.clone();
            div()
                .debug_selector(|| "stop-all-question".to_string())
                .flex()
                .flex_col()
                .gap_2()
                .w(px(280.))
                .text_role(TextRole::Body, cx)
                .child(labels::stop_all_question(stop_all.arms))
                .child(
                    div().flex().justify_end().child(
                        Button::new(STOP_ALL_CONFIRM_ID)
                            .debug_selector(|| STOP_ALL_CONFIRM_ID.to_string())
                            .danger()
                            .small()
                            .label(labels::STOP_ALL)
                            .on_click(move |_, window, cx| {
                                popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                                stop_every_arm(&view, cx);
                            }),
                    ),
                )
                .into_any_element()
        })
        .into_any_element()
}

pub fn header_error(error: String, cx: &App) -> impl IntoElement {
    div()
        .debug_selector(|| HEADER_ERROR_ID.to_string())
        .px_4()
        .py_1()
        .text_role(TextRole::Body, cx)
        .text_color(cx.theme().danger)
        .child(error)
}

fn stop_every_arm(view: &WeakEntity<SessionView>, cx: &mut App) {
    view.update(cx, |view, cx| view.stop_all(cx)).ok();
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::arm::ArmId;
    use tako_protocol::session::ArmState;
    use tako_protocol::storage::RepoId;
    use tako_protocol::trust::ArmConfig;

    use super::*;

    fn arm(name: &str, state: ArmState, in_turn: bool) -> SessionArm {
        SessionArm {
            arm: ArmId(name.to_string()),
            agent: "claude-code".to_string(),
            repo: RepoId("github.com/acme/api".to_string()),
            worktree: PathBuf::from("/Users/example/.tako/worktrees/api"),
            branch: format!("tako/api/{name}"),
            state,
            mode: None,
            model: None,
            paused: None,
            in_turn,
            failure: None,
            goes_on: false,
            has_agent_session: true,
            prompt_waits: false,
            config: ArmConfig::On,
        }
    }

    #[test]
    fn stop_all_counts_the_arms_that_havent_stopped() {
        let arms = [
            arm("codex-1", ArmState::Running, false),
            arm("codex-2", ArmState::Stopped, false),
            arm("codex-3", ArmState::Failed, false),
            arm("claude-code-1", ArmState::Attached, false),
        ];
        assert_eq!(
            StopAll::of(&arms, false),
            StopAll {
                arms: 2,
                asks: false,
                busy: false
            }
        );
    }

    #[test]
    fn stop_all_asks_first_when_an_arm_is_in_a_turn() {
        let arms = [
            arm("codex-1", ArmState::Running, true),
            arm("codex-2", ArmState::Running, false),
        ];
        assert!(StopAll::of(&arms, false).asks);
    }

    #[test]
    fn stop_all_is_off_with_no_arm_to_stop() {
        let arms = [arm("codex-1", ArmState::Stopped, false)];
        assert!(StopAll::of(&arms, false).is_off());
        assert!(StopAll::of(&[], false).is_off());
    }
}
