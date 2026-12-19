use agent_client_protocol::v1::schema::{
    SessionConfigKind, SessionConfigOption, SessionConfigSelectOptions,
};
use tako_protocol::agent::PermissionMode;

use super::client::AgentSession;
use crate::agents::profile::Modes;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModeChoice {
    ConfigOption {
        option: String,
        value: String,
        refuse_all: bool,
    },
    SessionMode {
        value: String,
        refuse_all: bool,
    },
    SetByAgent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeNotOffered(pub String);

impl ModeChoice {
    pub fn refuse_all(&self) -> bool {
        match self {
            ModeChoice::ConfigOption { refuse_all, .. }
            | ModeChoice::SessionMode { refuse_all, .. } => *refuse_all,
            ModeChoice::SetByAgent => false,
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
    let row = modes.value(mode).ok_or_else(|| {
        ModeNotOffered(format!(
            "{agent} doesn't offer the mode {}.",
            mode_name(mode)
        ))
    })?;
    let refuse_all = row.refuse_all;
    let value = row.value.clone();
    if let Some(option) = find_option(&session.config_options, &modes.option) {
        return if lists_value(option, &value) {
            Ok(ModeChoice::ConfigOption {
                option: modes.option.clone(),
                value,
                refuse_all,
            })
        } else {
            Err(not_listed(agent, &value))
        };
    }
    if offers_session_mode(session, &value) {
        return Ok(ModeChoice::SessionMode { value, refuse_all });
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

fn not_listed(agent: &str, value: &str) -> ModeNotOffered {
    ModeNotOffered(format!("{agent} doesn't list `{value}`."))
}

fn mode_name(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::ReadOnly => "Read only",
        PermissionMode::Ask => "Ask",
        PermissionMode::AcceptEdits => "Accept edits",
        PermissionMode::AutoReview => "Auto review",
        PermissionMode::FullAccess => "Full access",
    }
}

#[cfg(test)]
mod tests {
    use agent_client_protocol::v1::schema::{
        SessionConfigSelect, SessionConfigSelectOption, SessionId, SessionMode, SessionModeState,
    };

    use super::*;
    use crate::agents::profile::ModeValue;

    fn modes() -> Modes {
        Modes {
            option: "mode".to_string(),
            read_only: Some(ModeValue {
                value: "read-only".to_string(),
                refuse_all: true,
            }),
            ask: None,
            accept_edits: Some(ModeValue {
                value: "workspace-write".to_string(),
                refuse_all: false,
            }),
            auto_review: Some(ModeValue {
                value: "agent".to_string(),
                refuse_all: false,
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
            modes: None,
        }
    }

    fn bare_session() -> AgentSession {
        AgentSession {
            id: SessionId::new("s"),
            config_options: Vec::new(),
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
                refuse_all: false,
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
    fn keeps_refuse_all() {
        let choice = choose(
            "codex",
            Some(&modes()),
            PermissionMode::ReadOnly,
            &session_with(&["read-only"]),
        )
        .unwrap();
        assert!(choice.refuse_all());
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
                refuse_all: false,
            }
        );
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
