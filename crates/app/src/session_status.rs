use std::collections::BTreeMap;

use tako_app::live_sessions::LiveSession;
use tako_protocol::session::{ArmState, SessionArm};
use tako_protocol::types::{SessionId, SessionSummary};

use crate::connection::Connection;
use crate::labels;
use crate::link_state::arms_working;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Asking,
    Failed,
    Working,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusLine {
    pub tone: Tone,
    pub text: String,
}

pub fn lines(connection: &Connection) -> BTreeMap<SessionId, StatusLine> {
    connection
        .sessions()
        .iter()
        .filter_map(|summary| Some((summary.session.clone(), line(summary, connection)?)))
        .collect()
}

pub fn asking_lines(connection: &Connection) -> BTreeMap<SessionId, String> {
    connection
        .sessions()
        .iter()
        .filter_map(|summary| Some((summary.session.clone(), asking(summary, connection)?)))
        .collect()
}

fn line(summary: &SessionSummary, connection: &Connection) -> Option<StatusLine> {
    if let Some(text) = asking(summary, connection) {
        return Some(StatusLine {
            tone: Tone::Asking,
            text,
        });
    }
    arms_line(connection.live_sessions().session(&summary.session)?)
}

fn asking(summary: &SessionSummary, connection: &Connection) -> Option<String> {
    let live = connection.live_sessions();
    let asked = live.prompts(&summary.session).next()?;
    Some(labels::prompt_meta(&asked.arm, &asked.tool_call))
}

fn arms_line(session: &LiveSession) -> Option<StatusLine> {
    let arms = &session.info().arms;
    let is_starting = |arm: &&SessionArm| session.starting(&arm.arm).is_some();
    let failed = arms
        .iter()
        .find(|arm| arm.state == ArmState::Failed && !is_starting(arm))
        .map(|arm| (Tone::Failed, labels::arm_has_failed(&arm.arm)));
    let starting = arms
        .iter()
        .find(is_starting)
        .map(|arm| (Tone::Working, labels::arm_is_starting(&arm.arm)));
    let in_turn = arms.iter().filter(|arm| arm.in_turn).count();
    let working = u32::try_from(in_turn)
        .ok()
        .filter(|count| *count > 0)
        .map(arms_working);
    let (tone, first) = failed
        .or(starting)
        .map_or((Tone::Working, None), |(tone, text)| (tone, Some(text)));
    let parts: Vec<String> = first.into_iter().chain(working).collect();
    (!parts.is_empty()).then(|| StatusLine {
        tone,
        text: parts.join(" · "),
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;
    use tako_app::live_sessions::LiveSessions;
    use tako_protocol::agent::PermissionMode;
    use tako_protocol::arm::ArmId;
    use tako_protocol::method;
    use tako_protocol::session::SessionInfo;
    use tako_protocol::storage::RepoId;
    use tako_protocol::trust::ArmConfig;

    use super::*;

    fn arm(name: &str, state: ArmState, in_turn: bool) -> SessionArm {
        SessionArm {
            arm: ArmId(name.to_string()),
            agent: "codex".to_string(),
            repo: RepoId("github.com/acme/api".to_string()),
            worktree: PathBuf::from("/worktrees").join(name),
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

    fn api() -> SessionId {
        SessionId("api".to_string())
    }

    fn session_with(arms: Vec<SessionArm>) -> LiveSessions {
        let mut live = LiveSessions::default();
        live.apply_session(SessionInfo {
            session: api(),
            folders: Vec::new(),
            repos: Vec::new(),
            mode: PermissionMode::Ask,
            model: None,
            arms,
            first_message: None,
            task: None,
        });
        live
    }

    fn shown(live: &LiveSessions) -> Option<(Tone, String)> {
        let line = arms_line(live.session(&api()).unwrap())?;
        Some((line.tone, line.text))
    }

    #[test]
    fn a_failed_arm_comes_first_then_the_working_ones() {
        let live = session_with(vec![
            arm("writer", ArmState::Running, true),
            arm("reader", ArmState::Failed, false),
            arm("tester", ArmState::Running, true),
        ]);
        let expected = "reader failed · 2 arms working".to_string();
        assert_eq!(shown(&live), Some((Tone::Failed, expected)));
    }

    #[test]
    fn a_failed_arm_alone_says_only_that() {
        let live = session_with(vec![
            arm("reader", ArmState::Failed, false),
            arm("writer", ArmState::Stopped, false),
        ]);
        assert_eq!(
            shown(&live),
            Some((Tone::Failed, "reader failed".to_string()))
        );
    }

    #[test]
    fn an_arm_that_starts_again_is_starting() {
        let mut live = session_with(vec![
            arm("reader", ArmState::Failed, false),
            arm("writer", ArmState::Running, true),
        ]);
        assert!(live.start_again(&ArmId("reader".to_string())));
        let expected = "reader starting · 1 arm working".to_string();
        assert_eq!(shown(&live), Some((Tone::Working, expected)));
    }

    #[test]
    fn a_session_with_no_arm_at_work_has_no_line() {
        let live = session_with(vec![arm("writer", ArmState::Running, false)]);
        assert_eq!(shown(&live), None);
        let mut live = live;
        live.note(method::ARM_TURN_STARTED, Some(json!({"arm": "writer"})));
        let expected = "1 arm working".to_string();
        assert_eq!(shown(&live), Some((Tone::Working, expected)));
    }
}
