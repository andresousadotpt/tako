use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div,
};
use gpui_component::ActiveTheme;
use gpui_component::select::SelectItem;
use tako_protocol::agent::{Agent, PermissionMode};
use tako_protocol::mode::ArmMode;
use tako_protocol::session::SessionArm;

use crate::labels;
use crate::theme::type_scale::{TextRole, TextRoleExt};

const WARNS_ABOUT_DENY_RULES: [PermissionMode; 2] =
    [PermissionMode::AutoReview, PermissionMode::FullAccess];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeOption {
    pub mode: PermissionMode,
    pub grayed_out: Option<String>,
    pub is_locked: bool,
    pub notes: Vec<String>,
}

pub fn key(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::ReadOnly => "read-only",
        PermissionMode::Ask => "ask",
        PermissionMode::AcceptEdits => "accept-edits",
        PermissionMode::AutoReview => "auto-review",
        PermissionMode::FullAccess => "full-access",
    }
}

pub fn option_id(mode: PermissionMode) -> String {
    format!("mode-option-{}", key(mode))
}

pub fn note_id(mode: PermissionMode) -> String {
    format!("mode-option-note-{}", key(mode))
}

pub fn header_modes(arms: &[SessionArm], agent: Option<&Agent>) -> Vec<ModeOption> {
    let reporting = reporting(arms);
    PermissionMode::ALL
        .into_iter()
        .map(|mode| {
            if reporting.is_empty() {
                before_any_arm(mode, agent)
            } else {
                with_arms(mode, &reporting)
            }
        })
        .collect()
}

impl ModeOption {
    pub fn is_offered(&self) -> bool {
        self.grayed_out.is_none() && !self.is_locked
    }
}

pub fn only_read() -> Vec<ModeOption> {
    PermissionMode::ALL
        .into_iter()
        .map(|mode| ModeOption {
            mode,
            grayed_out: None,
            is_locked: mode != PermissionMode::ReadOnly,
            notes: Vec::new(),
        })
        .collect()
}

pub fn why_not_offered(arms: &[SessionArm], agent: Option<&Agent>) -> String {
    match agent {
        Some(agent) if reporting(arms).is_empty() => labels::doesnt_offer_it(&agent.shown_name),
        _ => labels::NO_ARM_OFFERS_IT.to_string(),
    }
}

fn reporting(arms: &[SessionArm]) -> Vec<&ArmMode> {
    arms.iter()
        .filter(|arm| arm.state.is_live())
        .filter_map(|arm| arm.mode.as_ref())
        .collect()
}

fn before_any_arm(mode: PermissionMode, agent: Option<&Agent>) -> ModeOption {
    let grayed_out = agent
        .filter(|agent| !agent.modes.is_empty() && !agent.modes.contains(&mode))
        .map(|agent| labels::mode_not_offered(&agent.shown_name, mode));
    ModeOption {
        mode,
        grayed_out,
        is_locked: false,
        notes: Vec::new(),
    }
}

fn with_arms(mode: PermissionMode, arms: &[&ArmMode]) -> ModeOption {
    let (refusing, taking): (Vec<&ArmMode>, Vec<&ArmMode>) = arms
        .iter()
        .copied()
        .partition(|arm| reason_against(arm, mode).is_some());
    if taking.is_empty() {
        return ModeOption {
            mode,
            grayed_out: refusing
                .first()
                .and_then(|arm| reason_against(arm, mode))
                .map(str::to_string),
            is_locked: false,
            notes: Vec::new(),
        };
    }
    let keeps = refusing
        .iter()
        .map(|arm| labels::keeps_mode(&arm.arm, arm.mode));
    let warnings = taking
        .iter()
        .filter(|_| WARNS_ABOUT_DENY_RULES.contains(&mode))
        .filter_map(|arm| arm.deny_warning.clone());
    let mut notes: Vec<String> = keeps.chain(warnings).collect();
    notes.dedup();
    ModeOption {
        mode,
        grayed_out: None,
        is_locked: false,
        notes,
    }
}

fn reason_against(arm: &ArmMode, mode: PermissionMode) -> Option<&str> {
    arm.grayed_out
        .iter()
        .find(|grayed| grayed.mode == mode)
        .map(|grayed| grayed.reason.as_str())
}

impl ModeOption {
    fn note(&self) -> Option<String> {
        match &self.grayed_out {
            Some(reason) => Some(reason.clone()),
            None if self.notes.is_empty() => None,
            None => Some(self.notes.join(" · ")),
        }
    }
}

impl SelectItem for ModeOption {
    type Value = PermissionMode;

    fn title(&self) -> SharedString {
        self.mode.name().into()
    }

    fn value(&self) -> &PermissionMode {
        &self.mode
    }

    fn disabled(&self) -> bool {
        !self.is_offered()
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let option = option_id(self.mode);
        let note = note_id(self.mode);
        div()
            .debug_selector(move || option)
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(div().flex_none().child(self.mode.name()))
            .children(self.note().map(|text| {
                div()
                    .debug_selector(move || note)
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Detail, cx)
                    .text_color(cx.theme().muted_foreground)
                    .child(text)
            }))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use tako_protocol::agent::{AgentSource, AgentState};
    use tako_protocol::arm::ArmId;
    use tako_protocol::mode::GrayedOutMode;
    use tako_protocol::session::ArmState;
    use tako_protocol::storage::RepoId;
    use tako_protocol::trust::ArmConfig;

    use super::*;

    fn arm(name: &str, mode: Option<ArmMode>) -> SessionArm {
        SessionArm {
            arm: ArmId(name.to_string()),
            agent: "codex".to_string(),
            repo: RepoId("github.com/acme/api".to_string()),
            worktree: Some(PathBuf::from("/Users/example/.tako/worktrees/api").join(name)),
            branch: Some(format!("tako/api/{name}")),
            your_folder: None,
            state: ArmState::Running,
            mode,
            model: None,
            paused: None,
            in_turn: false,
            waits_for: None,
            waits_for_fetch: false,
            failure: None,
            goes_on: false,
            has_agent_session: true,
            prompt_waits: false,
            config: ArmConfig::On,
            usage: None,
        }
    }

    fn arm_mode(name: &str, grayed: &[PermissionMode], deny_warning: Option<&str>) -> ArmMode {
        ArmMode {
            arm: ArmId(name.to_string()),
            mode: Some(PermissionMode::Ask),
            grayed_out: grayed
                .iter()
                .map(|mode| GrayedOutMode {
                    mode: *mode,
                    reason: format!("{name} can't take {}", mode.name()),
                })
                .collect(),
            reason: None,
            deny_warning: deny_warning.map(str::to_string),
        }
    }

    fn agent(modes: Vec<PermissionMode>) -> Agent {
        Agent {
            name: "claude-code".to_string(),
            shown_name: "Claude Code".to_string(),
            source: AgentSource::Shipped,
            state: AgentState::Ready,
            reason: None,
            version: None,
            modes,
            models: Vec::new(),
            model_names: BTreeMap::new(),
            grayed_out_models: Vec::new(),
            efforts: Vec::new(),
            attach: None,
            hides_tools: Vec::new(),
            has_sandbox: false,
            details: None,
            copy: None,
            update: None,
            is_signed_out: false,
            can_sign_in: false,
            copy_bytes: None,
        }
    }

    fn option(options: &[ModeOption], mode: PermissionMode) -> &ModeOption {
        options
            .iter()
            .find(|option| option.mode == mode)
            .expect("every mode has an option")
    }

    #[test]
    fn the_options_go_from_strictest_to_most_open() {
        let modes: Vec<PermissionMode> = header_modes(&[], None)
            .into_iter()
            .map(|option| option.mode)
            .collect();
        assert_eq!(modes, PermissionMode::ALL);
    }

    #[test]
    fn where_arms_only_read_you_cant_pick_another_mode() {
        let open: Vec<PermissionMode> = only_read()
            .into_iter()
            .filter(ModeOption::is_offered)
            .map(|option| option.mode)
            .collect();
        assert_eq!(open, [PermissionMode::ReadOnly]);
    }

    #[test]
    fn with_no_arm_the_agent_grays_out_the_modes_it_doesnt_list() {
        let agent = agent(vec![PermissionMode::Ask, PermissionMode::AcceptEdits]);
        let options = header_modes(&[], Some(&agent));
        assert_eq!(
            option(&options, PermissionMode::ReadOnly)
                .grayed_out
                .as_deref(),
            Some("Claude Code doesn't offer the mode Read only.")
        );
        assert_eq!(option(&options, PermissionMode::Ask).grayed_out, None);
    }

    #[test]
    fn an_agent_that_sets_its_own_mode_grays_out_nothing() {
        let agent = agent(Vec::new());
        let options = header_modes(&[], Some(&agent));
        assert!(options.iter().all(|option| option.grayed_out.is_none()));
    }

    #[test]
    fn a_mode_every_arm_grays_out_shows_the_first_arms_reason() {
        let arms = [
            arm(
                "codex-1",
                Some(arm_mode("codex-1", &[PermissionMode::FullAccess], None)),
            ),
            arm(
                "codex-2",
                Some(arm_mode("codex-2", &[PermissionMode::FullAccess], None)),
            ),
        ];
        let options = header_modes(&arms, Some(&agent(Vec::new())));
        assert_eq!(
            option(&options, PermissionMode::FullAccess)
                .grayed_out
                .as_deref(),
            Some("codex-1 can't take Full access")
        );
    }

    #[test]
    fn a_mode_some_arms_gray_out_says_which_arm_keeps_its_mode() {
        let arms = [
            arm(
                "codex-1",
                Some(arm_mode("codex-1", &[PermissionMode::ReadOnly], None)),
            ),
            arm("claude-code-1", Some(arm_mode("claude-code-1", &[], None))),
        ];
        let read_only = header_modes(&arms, None)
            .into_iter()
            .find(|option| option.mode == PermissionMode::ReadOnly)
            .expect("Read only has an option");
        assert_eq!(read_only.grayed_out, None);
        assert_eq!(read_only.notes, ["codex-1 keeps Ask"]);
    }

    #[test]
    fn auto_review_and_full_access_show_the_deny_warning() {
        let warning = "No deny rules reach codex in this mode";
        let arms = [arm(
            "codex-1",
            Some(arm_mode("codex-1", &[], Some(warning))),
        )];
        let options = header_modes(&arms, None);
        assert_eq!(
            option(&options, PermissionMode::AutoReview).notes,
            [warning]
        );
        assert_eq!(
            option(&options, PermissionMode::FullAccess).notes,
            [warning]
        );
        assert!(
            option(&options, PermissionMode::AcceptEdits)
                .notes
                .is_empty()
        );
    }

    #[test]
    fn the_agent_refuses_a_mode_before_its_arm_reports_one() {
        let agent = agent(vec![PermissionMode::Ask]);
        let no_mode_yet = [arm("codex-1", None)];
        let with_a_mode = [arm("codex-1", Some(arm_mode("codex-1", &[], None)))];
        assert_eq!(
            why_not_offered(&no_mode_yet, Some(&agent)),
            "Claude Code doesn't offer it"
        );
        assert_eq!(
            why_not_offered(&with_a_mode, Some(&agent)),
            "No arm offers it"
        );
    }

    #[test]
    fn stopped_arms_and_arms_with_no_mode_yet_dont_count() {
        let mut stopped = arm(
            "codex-1",
            Some(arm_mode("codex-1", &[PermissionMode::Ask], None)),
        );
        stopped.state = ArmState::Stopped;
        let arms = [stopped, arm("codex-2", None)];
        let agent = agent(vec![PermissionMode::Ask]);
        let options = header_modes(&arms, Some(&agent));
        assert_eq!(option(&options, PermissionMode::Ask).grayed_out, None);
        assert!(
            option(&options, PermissionMode::ReadOnly)
                .grayed_out
                .is_some()
        );
    }
}
