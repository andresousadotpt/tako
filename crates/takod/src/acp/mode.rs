use agent_client_protocol::v1::schema::{
    SessionConfigKind, SessionConfigOption, SessionConfigSelectOptions,
};
use serde_json::Value;
use tako_protocol::agent::PermissionMode;
use tako_protocol::mode::GrayedOutMode;

use super::client::AgentSession;
use crate::agents::profile::{Answers, Modes};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModeChoice {
    ConfigOption {
        option: String,
        value: String,
        answers: Answers,
    },
    SessionMode {
        value: String,
        answers: Answers,
    },
    SetByAgent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeNotOffered(pub String);

impl ModeChoice {
    pub fn answers(&self) -> Answers {
        match self {
            ModeChoice::ConfigOption { answers, .. } | ModeChoice::SessionMode { answers, .. } => {
                *answers
            }
            ModeChoice::SetByAgent => Answers::FromRules,
        }
    }

    pub fn value(&self) -> Option<&str> {
        match self {
            ModeChoice::ConfigOption { value, .. } | ModeChoice::SessionMode { value, .. } => {
                Some(value)
            }
            ModeChoice::SetByAgent => None,
        }
    }
}

pub fn choose(
    agent: &str,
    modes: Option<&Modes>,
    mode: PermissionMode,
    session: &AgentSession,
) -> Result<ModeChoice, ModeNotOffered> {
    let Some(modes) = modes else {
        return Ok(ModeChoice::SetByAgent);
    };
    let row = modes.value(mode).ok_or_else(|| not_offered(agent, mode))?;
    let answers = row.answers();
    let value = row.value.clone();
    if let Some(option) = find_option(&session.config_options, &modes.option) {
        return if lists_value(option, &value) {
            Ok(ModeChoice::ConfigOption {
                option: modes.option.clone(),
                value,
                answers,
            })
        } else {
            Err(not_listed(agent, &value))
        };
    }
    if offers_session_mode(session, &value) {
        return Ok(ModeChoice::SessionMode { value, answers });
    }
    if session.config_options.is_empty() && session.modes.is_none() {
        return Ok(ModeChoice::SetByAgent);
    }
    Err(not_listed(agent, &value))
}

fn find_option<'a>(
    options: &'a [SessionConfigOption],
    id: &str,
) -> Option<&'a SessionConfigOption> {
    options.iter().find(|option| option.id.0.as_ref() == id)
}

fn lists_value(option: &SessionConfigOption, value: &str) -> bool {
    let SessionConfigKind::Select(select) = &option.kind else {
        return false;
    };
    match &select.options {
        SessionConfigSelectOptions::Ungrouped(options) => options
            .iter()
            .any(|option| option.value.0.as_ref() == value),
        SessionConfigSelectOptions::Grouped(groups) => groups
            .iter()
            .flat_map(|group| &group.options)
            .any(|option| option.value.0.as_ref() == value),
        _ => false,
    }
}

fn offers_session_mode(session: &AgentSession, value: &str) -> bool {
    session.modes.as_ref().is_some_and(|modes| {
        modes
            .available_modes
            .iter()
            .any(|mode| mode.id.0.as_ref() == value)
    })
}

pub fn not_offered(agent: &str, mode: PermissionMode) -> ModeNotOffered {
    ModeNotOffered(format!("{agent} doesn't offer the mode {}.", mode.name()))
}

fn not_listed(agent: &str, value: &str) -> ModeNotOffered {
    ModeNotOffered(format!("{agent} doesn't list `{value}`."))
}

pub fn grayed_out(agent: &str, modes: &Modes, session: &AgentSession) -> Vec<GrayedOutMode> {
    PermissionMode::ALL
        .into_iter()
        .filter_map(|mode| {
            choose(agent, Some(modes), mode, session)
                .err()
                .map(|not_offered| GrayedOutMode {
                    mode,
                    reason: not_offered.0,
                })
        })
        .collect()
}

pub fn most_open_with_value(modes: &Modes, value: &str) -> Option<PermissionMode> {
    PermissionMode::ALL
        .into_iter()
        .rev()
        .filter(|mode| !tako_allows_edits(modes, *mode))
        .find(|mode| modes.value(*mode).is_some_and(|row| row.value == value))
}

fn tako_allows_edits(modes: &Modes, mode: PermissionMode) -> bool {
    modes
        .value(mode)
        .is_some_and(|row| row.answers() == Answers::AllowEdits)
}

pub fn reported_value(update: &Value, option: &str) -> Option<String> {
    let reported = match update.get("sessionUpdate")?.as_str()? {
        CONFIG_OPTION_UPDATE => update
            .get("configOptions")?
            .as_array()?
            .iter()
            .find(|entry| entry.get("id").and_then(Value::as_str) == Some(option))?
            .get("currentValue")?,
        CURRENT_MODE_UPDATE => update.get("currentModeId")?,
        _ => return None,
    };
    reported.as_str().map(str::to_string)
}

pub fn reported_options(update: &Value) -> Option<Vec<SessionConfigOption>> {
    if update.get("sessionUpdate")?.as_str()? != CONFIG_OPTION_UPDATE {
        return None;
    }
    serde_json::from_value(update.get("configOptions")?.clone()).ok()
}

const CONFIG_OPTION_UPDATE: &str = "config_option_update";
const CURRENT_MODE_UPDATE: &str = "current_mode_update";

#[cfg(test)]
mod tests {
    use agent_client_protocol::v1::schema::{
        SessionConfigSelect, SessionConfigSelectOption, SessionId, SessionMode, SessionModeState,
    };

    use serde_json::json;

    use super::*;
    use crate::agents::profile::ModeValue;

    fn modes() -> Modes {
        Modes {
            env: std::collections::BTreeMap::new(),
            option: "mode".to_string(),
            read_only: Some(ModeValue {
                value: "read-only".to_string(),
                refuse_all: true,
                allow_edits: false,
            }),
            ask: None,
            accept_edits: Some(ModeValue {
                value: "workspace-write".to_string(),
                refuse_all: false,
                allow_edits: false,
            }),
            auto_review: Some(ModeValue {
                value: "agent".to_string(),
                refuse_all: false,
                allow_edits: false,
            }),
            full_access: None,
        }
    }

    fn session_with(values: &[&'static str]) -> AgentSession {
        let options: Vec<SessionConfigSelectOption> = values
            .iter()
            .map(|value| SessionConfigSelectOption::new(*value, *value))
            .collect();
        let select = SessionConfigSelect::new(values[0], options);
        AgentSession {
            id: SessionId::new("s"),
            config_options: vec![SessionConfigOption::new(
                "mode",
                "Mode",
                SessionConfigKind::Select(select),
            )],
            older_models: None,
            modes: None,
        }
    }

    fn bare_session() -> AgentSession {
        AgentSession {
            id: SessionId::new("s"),
            config_options: Vec::new(),
            older_models: None,
            modes: None,
        }
    }

    #[test]
    fn sets_the_mapped_value_with_the_config_option() {
        let choice = choose(
            "codex",
            Some(&modes()),
            PermissionMode::AcceptEdits,
            &session_with(&["agent", "workspace-write"]),
        )
        .unwrap();
        assert_eq!(
            choice,
            ModeChoice::ConfigOption {
                option: "mode".to_string(),
                value: "workspace-write".to_string(),
                answers: Answers::FromRules,
            }
        );
    }

    #[test]
    fn a_mode_with_no_row_isnt_offered() {
        let error = choose(
            "codex",
            Some(&modes()),
            PermissionMode::FullAccess,
            &session_with(&["agent"]),
        )
        .unwrap_err();
        assert_eq!(error.0, "codex doesn't offer the mode Full access.");
    }

    #[test]
    fn a_value_the_agent_doesnt_list_isnt_offered() {
        let error = choose(
            "codex",
            Some(&modes()),
            PermissionMode::AcceptEdits,
            &session_with(&["agent"]),
        )
        .unwrap_err();
        assert_eq!(error.0, "codex doesn't list `workspace-write`.");
    }

    #[test]
    fn keeps_who_answers() {
        let choice = choose(
            "codex",
            Some(&modes()),
            PermissionMode::ReadOnly,
            &session_with(&["read-only"]),
        )
        .unwrap();
        assert_eq!(choice.answers(), Answers::RefuseAll);
    }

    #[test]
    fn uses_session_modes_when_there_is_no_config_option() {
        let mut session = bare_session();
        session.modes = Some(SessionModeState::new(
            "agent",
            vec![SessionMode::new("workspace-write", "Write")],
        ));
        let choice = choose(
            "codex",
            Some(&modes()),
            PermissionMode::AcceptEdits,
            &session,
        )
        .unwrap();
        assert_eq!(
            choice,
            ModeChoice::SessionMode {
                value: "workspace-write".to_string(),
                answers: Answers::FromRules,
            }
        );
    }

    #[test]
    fn a_reported_value_never_means_the_mode_where_tako_allows_edits() {
        let mut modes = modes();
        let row = |allow_edits| {
            Some(ModeValue {
                value: "default".to_string(),
                refuse_all: false,
                allow_edits,
            })
        };
        modes.ask = row(false);
        modes.accept_edits = row(true);
        assert_eq!(
            most_open_with_value(&modes, "default"),
            Some(PermissionMode::Ask)
        );
    }

    #[test]
    fn grays_out_each_mode_with_its_reason() {
        let grayed = grayed_out(
            "codex",
            &modes(),
            &session_with(&["agent", "workspace-write"]),
        );
        let reasons: Vec<(PermissionMode, &str)> = grayed
            .iter()
            .map(|grayed| (grayed.mode, grayed.reason.as_str()))
            .collect();
        assert_eq!(
            reasons,
            [
                (PermissionMode::ReadOnly, "codex doesn't list `read-only`."),
                (PermissionMode::Ask, "codex doesn't offer the mode Ask."),
                (
                    PermissionMode::FullAccess,
                    "codex doesn't offer the mode Full access."
                ),
            ]
        );
    }

    #[test]
    fn a_value_maps_back_to_the_most_open_mode_with_it() {
        let mut modes = modes();
        modes.ask = modes.read_only.clone();
        assert_eq!(
            most_open_with_value(&modes, "read-only"),
            Some(PermissionMode::Ask)
        );
        assert_eq!(most_open_with_value(&modes, "dontAsk"), None);
    }

    #[test]
    fn reads_the_value_from_a_config_option_update() {
        let update = json!({
            "sessionUpdate": "config_option_update",
            "configOptions": [
                {"id": "model", "currentValue": "fast"},
                {"id": "mode", "currentValue": "agent"}
            ]
        });
        assert_eq!(reported_value(&update, "mode").as_deref(), Some("agent"));
    }

    #[test]
    fn reads_the_value_from_a_current_mode_update() {
        let update = json!({"sessionUpdate": "current_mode_update", "currentModeId": "plan"});
        assert_eq!(reported_value(&update, "mode").as_deref(), Some("plan"));
    }

    #[test]
    fn other_updates_report_no_value() {
        let update = json!({"sessionUpdate": "plan", "entries": []});
        assert_eq!(reported_value(&update, "mode"), None);
        assert_eq!(reported_options(&update), None);
    }

    #[test]
    fn reads_the_options_from_a_config_option_update() {
        let update = json!({
            "sessionUpdate": "config_option_update",
            "configOptions": [{"id": "mode", "name": "Mode", "type": "select", "currentValue": "agent", "options": [{"value": "agent", "name": "Agent"}]}]
        });
        let options = reported_options(&update).unwrap();
        assert_eq!(options[0].id.0.as_ref(), "mode");
    }

    #[test]
    fn an_agent_with_no_modes_sets_its_own() {
        let choice = choose(
            "fake",
            Some(&modes()),
            PermissionMode::AcceptEdits,
            &bare_session(),
        );
        assert_eq!(choice, Ok(ModeChoice::SetByAgent));
        let choice = choose(
            "fake",
            None,
            PermissionMode::AcceptEdits,
            &session_with(&["x"]),
        );
        assert_eq!(choice, Ok(ModeChoice::SetByAgent));
    }
}
