use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::ArmId;
use tako_protocol::mode::{ArmMode, GrayedOutMode};

use crate::acp::client::AgentSession;
use crate::acp::mode::{self, ModeChoice, ModeNotOffered};
use crate::agents::profile::{Answers, Modes};

pub struct ArmModes {
    shown_name: String,
    profile: Option<Modes>,
    session: AgentSession,
    mode: Option<PermissionMode>,
    choice: ModeChoice,
    pending: Option<PermissionMode>,
    only_reads: bool,
    turn_lacks_a_lock: bool,
    answered: Arc<AtomicBool>,
    changes_to_catch_up: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    Same,
    SetByAgent,
    NotOffered(String),
    Set(ModeChoice),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    Nothing,
    Changed,
    SetBack,
}

impl ArmModes {
    pub fn start(
        shown_name: &str,
        profile: Option<Modes>,
        session: AgentSession,
        mode: PermissionMode,
    ) -> Result<ArmModes, ModeNotOffered> {
        let choice = mode::choose(shown_name, profile.as_ref(), mode, &session)?;
        let mode = (choice != ModeChoice::SetByAgent).then_some(mode);
        Ok(ArmModes {
            shown_name: shown_name.to_string(),
            profile,
            session,
            mode,
            choice,
            pending: None,
            only_reads: false,
            turn_lacks_a_lock: false,
            answered: Arc::new(AtomicBool::new(false)),
            changes_to_catch_up: 0,
        })
    }

    pub fn choice(&self) -> &ModeChoice {
        &self.choice
    }

    pub fn mode(&self) -> Option<PermissionMode> {
        self.mode
    }

    pub fn set_only_reads(&mut self, only_reads: bool) {
        self.only_reads = only_reads;
    }

    pub fn set_turn_lacks_a_lock(&mut self, lacks_a_lock: bool) {
        self.turn_lacks_a_lock = lacks_a_lock;
    }

    pub fn only_reads(&self) -> bool {
        self.only_reads
    }

    pub fn may_write(&self) -> bool {
        self.mode != Some(PermissionMode::ReadOnly)
    }

    pub fn answers(&self) -> Answers {
        self.choice.answers()
    }

    pub fn switch(&self, mode: PermissionMode) -> Switch {
        if self.mode.is_none() {
            return Switch::SetByAgent;
        }
        if self.mode == Some(mode) {
            return Switch::Same;
        }
        match mode::choose(&self.shown_name, self.profile.as_ref(), mode, &self.session) {
            Ok(choice) => Switch::Set(choice),
            Err(not_offered) => Switch::NotOffered(not_offered.0),
        }
    }

    pub fn took(&mut self, mode: PermissionMode, choice: ModeChoice) {
        self.mode = Some(mode);
        self.choice = choice;
    }

    pub fn ignore_reports_until_caught_up(&mut self) {
        self.changes_to_catch_up += 1;
    }

    pub fn caught_up(&mut self) {
        self.changes_to_catch_up = self.changes_to_catch_up.saturating_sub(1);
    }

    pub fn defer(&mut self, mode: PermissionMode) {
        self.pending = Some(mode);
    }

    pub fn take_pending(&mut self) -> Option<PermissionMode> {
        self.pending.take()
    }

    pub fn answered_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.answered)
    }

    pub fn turn_started(&self) {
        self.answered.store(false, Ordering::SeqCst);
    }

    pub fn react(&mut self, update: &Value) -> Reaction {
        let Some(profile) = self.profile.clone() else {
            return Reaction::Nothing;
        };
        let options_changed = self.refresh_options(update);
        if self.changes_to_catch_up > 0 {
            return changed_if(options_changed);
        }
        let Some(value) = mode::reported_value(update, &profile.option) else {
            return changed_if(options_changed);
        };
        if self.mode.is_none() || self.choice.value() == Some(value.as_str()) {
            return changed_if(options_changed);
        }
        match mode::most_open_with_value(&profile, &value) {
            Some(reported) if self.may_follow(reported) => {
                if self.turn_lacks_a_lock && self.opens_with(reported) {
                    self.defer(reported);
                    return Reaction::SetBack;
                }
                self.follow(reported)
            }
            _ => {
                tracing::warn!(
                    agent = self.shown_name,
                    value,
                    "the agent opened its own mode, so tako set it back"
                );
                Reaction::SetBack
            }
        }
    }

    pub fn notice(&self, arm: &ArmId, reason: Option<String>) -> ArmMode {
        ArmMode {
            arm: arm.clone(),
            mode: self.mode,
            grayed_out: self.grayed_out(),
            reason,
            deny_warning: None,
        }
    }

    fn grayed_out(&self) -> Vec<GrayedOutMode> {
        match (&self.profile, self.mode) {
            (Some(profile), Some(_)) => mode::grayed_out(&self.shown_name, profile, &self.session),
            _ => Vec::new(),
        }
    }

    fn refresh_options(&mut self, update: &Value) -> bool {
        let Some(options) = mode::reported_options(update) else {
            return false;
        };
        let before = self.grayed_out();
        self.session.config_options = options;
        before != self.grayed_out()
    }

    fn opens_with(&self, reported: PermissionMode) -> bool {
        self.mode.is_some_and(|current| reported > current)
    }

    fn may_follow(&self, reported: PermissionMode) -> bool {
        !self.opens_with(reported)
            || (!self.only_reads && self.answered.swap(false, Ordering::SeqCst))
    }

    fn follow(&mut self, reported: PermissionMode) -> Reaction {
        match mode::choose(
            &self.shown_name,
            self.profile.as_ref(),
            reported,
            &self.session,
        ) {
            Ok(choice) => {
                self.took(reported, choice);
                Reaction::Changed
            }
            Err(_) => Reaction::SetBack,
        }
    }
}

fn changed_if(changed: bool) -> Reaction {
    if changed {
        Reaction::Changed
    } else {
        Reaction::Nothing
    }
}

#[cfg(test)]
mod tests {
    use agent_client_protocol::v1::schema::{
        SessionConfigKind, SessionConfigOption, SessionConfigSelect, SessionConfigSelectOption,
        SessionId,
    };
    use serde_json::json;

    use super::*;
    use crate::agents::profile::ModeValue;

    const VALUES: [&str; 4] = ["read-only", "workspace-write", "agent", "agent-full-access"];

    fn row(value: &str, refuse_all: bool) -> Option<ModeValue> {
        Some(ModeValue {
            value: value.to_string(),
            refuse_all,
            allow_edits: false,
        })
    }

    fn codex() -> Modes {
        Modes {
            option: "mode".to_string(),
            read_only: row("read-only", true),
            ask: row("read-only", false),
            accept_edits: row("workspace-write", false),
            auto_review: row("agent", false),
            full_access: row("agent-full-access", false),
            env: std::collections::BTreeMap::new(),
        }
    }

    fn mode_option(values: &[&str]) -> SessionConfigOption {
        let options: Vec<SessionConfigSelectOption> = values
            .iter()
            .map(|value| SessionConfigSelectOption::new(value.to_string(), value.to_string()))
            .collect();
        let select = SessionConfigSelect::new(values[0].to_string(), options);
        SessionConfigOption::new("mode", "Mode", SessionConfigKind::Select(select))
    }

    fn session(values: &[&str]) -> AgentSession {
        AgentSession {
            id: SessionId::new("s"),
            config_options: vec![mode_option(values)],
            older_models: None,
            modes: None,
        }
    }

    fn arm_modes(mode: PermissionMode) -> ArmModes {
        ArmModes::start("codex", Some(codex()), session(&VALUES), mode).unwrap()
    }

    fn agent_set(value: &str) -> Value {
        json!({
            "sessionUpdate": "config_option_update",
            "configOptions": [{
                "id": "mode", "name": "Mode", "type": "select", "currentValue": value,
                "options": VALUES.iter().map(|value| json!({"value": value, "name": value})).collect::<Vec<_>>()
            }]
        })
    }

    fn mode_of(modes: &ArmModes) -> Option<PermissionMode> {
        modes.notice(&ArmId("a".to_string()), None).mode
    }

    #[test]
    fn follows_a_stricter_mode() {
        let mut modes = arm_modes(PermissionMode::AcceptEdits);
        assert_eq!(modes.react(&agent_set("read-only")), Reaction::Changed);
        assert_eq!(mode_of(&modes), Some(PermissionMode::Ask));
        assert_eq!(modes.answers(), Answers::FromRules);
    }

    #[test]
    fn a_report_from_before_a_change_doesnt_count() {
        let mut modes = arm_modes(PermissionMode::FullAccess);
        modes.ignore_reports_until_caught_up();
        assert_eq!(modes.react(&agent_set("read-only")), Reaction::Nothing);
        modes.caught_up();
        assert_eq!(
            modes.react(&agent_set("agent-full-access")),
            Reaction::Nothing
        );
        assert_eq!(mode_of(&modes), Some(PermissionMode::FullAccess));
        assert_eq!(modes.react(&agent_set("read-only")), Reaction::Changed);
    }

    #[test]
    fn sets_a_more_open_mode_back() {
        let mut modes = arm_modes(PermissionMode::AcceptEdits);
        assert_eq!(modes.react(&agent_set("agent")), Reaction::SetBack);
        assert_eq!(mode_of(&modes), Some(PermissionMode::AcceptEdits));
        assert_eq!(modes.choice().value(), Some("workspace-write"));
    }

    #[test]
    fn follows_a_more_open_mode_after_your_answer() {
        let mut modes = arm_modes(PermissionMode::Ask);
        modes.answered_flag().store(true, Ordering::SeqCst);
        assert_eq!(
            modes.react(&agent_set("workspace-write")),
            Reaction::Changed
        );
        assert_eq!(mode_of(&modes), Some(PermissionMode::AcceptEdits));
        assert_eq!(modes.react(&agent_set("agent")), Reaction::SetBack);
    }

    #[test]
    fn a_turn_that_lacks_a_lock_keeps_its_mode_until_it_ends() {
        let mut modes = arm_modes(PermissionMode::ReadOnly);
        modes.set_turn_lacks_a_lock(true);
        modes.answered_flag().store(true, Ordering::SeqCst);
        assert_eq!(
            modes.react(&agent_set("workspace-write")),
            Reaction::SetBack
        );
        assert_eq!(mode_of(&modes), Some(PermissionMode::ReadOnly));
        assert_eq!(modes.take_pending(), Some(PermissionMode::AcceptEdits));
    }

    #[test]
    fn where_arms_only_read_your_answer_opens_no_mode() {
        let mut modes = arm_modes(PermissionMode::ReadOnly);
        modes.set_only_reads(true);
        modes.answered_flag().store(true, Ordering::SeqCst);
        assert_eq!(
            modes.react(&agent_set("workspace-write")),
            Reaction::SetBack
        );
        assert_eq!(modes.take_pending(), None);
    }

    #[test]
    fn a_new_turn_forgets_your_answer() {
        let mut modes = arm_modes(PermissionMode::Ask);
        modes.answered_flag().store(true, Ordering::SeqCst);
        modes.turn_started();
        assert_eq!(modes.react(&agent_set("agent")), Reaction::SetBack);
    }

    #[test]
    fn a_value_with_no_row_is_set_back() {
        let mut modes = arm_modes(PermissionMode::FullAccess);
        assert_eq!(modes.react(&agent_set("custom-profile")), Reaction::SetBack);
    }

    #[test]
    fn the_same_value_changes_nothing() {
        let mut modes = arm_modes(PermissionMode::AcceptEdits);
        assert_eq!(
            modes.react(&agent_set("workspace-write")),
            Reaction::Nothing
        );
    }

    #[test]
    fn a_shorter_option_list_grays_out_more_modes() {
        let mut modes = arm_modes(PermissionMode::AcceptEdits);
        let update = json!({
            "sessionUpdate": "config_option_update",
            "configOptions": [{
                "id": "mode", "name": "Mode", "type": "select", "currentValue": "workspace-write",
                "options": [{"value": "workspace-write", "name": "Write"}]
            }]
        });
        assert_eq!(modes.react(&update), Reaction::Changed);
        let grayed = modes.notice(&ArmId("a".to_string()), None).grayed_out;
        assert_eq!(grayed.len(), 4);
    }

    #[test]
    fn switch_checks_the_mode_against_the_agent() {
        let modes = ArmModes::start(
            "codex",
            Some(codex()),
            session(&["workspace-write"]),
            PermissionMode::AcceptEdits,
        )
        .unwrap();
        assert_eq!(modes.switch(PermissionMode::AcceptEdits), Switch::Same);
        assert_eq!(
            modes.switch(PermissionMode::AutoReview),
            Switch::NotOffered("codex doesn't list `agent`.".to_string())
        );
    }

    #[test]
    fn an_agent_that_sets_its_own_mode_takes_no_switch() {
        let modes =
            ArmModes::start("fake", None, session(&VALUES), PermissionMode::AcceptEdits).unwrap();
        assert_eq!(modes.switch(PermissionMode::Ask), Switch::SetByAgent);
        assert_eq!(mode_of(&modes), None);
    }
}
