use std::collections::BTreeMap;

use tako_protocol::types::{SessionId, SessionState, SessionStateChanged};

pub type States = BTreeMap<SessionId, SessionState>;

pub fn derive<'a>(
    in_turn: impl IntoIterator<Item = &'a SessionId>,
    asking: impl IntoIterator<Item = &'a SessionId>,
) -> States {
    let mut states = States::new();
    for session in in_turn {
        states.insert(session.clone(), SessionState::Running);
    }
    for session in asking {
        states.insert(session.clone(), SessionState::NeedsYou);
    }
    states
}

pub fn of(states: &States, session: &SessionId) -> SessionState {
    states.get(session).copied().unwrap_or_default()
}

pub fn changes(sent: &States, now: &States) -> Vec<SessionStateChanged> {
    let mut sessions: Vec<&SessionId> = sent.keys().chain(now.keys()).collect();
    sessions.sort();
    sessions.dedup();
    sessions
        .into_iter()
        .filter(|session| of(sent, session) != of(now, session))
        .map(|session| SessionStateChanged {
            session: session.clone(),
            state: of(now, session),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> SessionId {
        SessionId(name.to_string())
    }

    #[test]
    fn a_session_with_no_turn_and_no_prompt_is_done() {
        let states = derive([], []);
        assert_eq!(of(&states, &id("api")), SessionState::Done);
    }

    #[test]
    fn an_arm_in_a_turn_makes_its_session_running() {
        let states = derive([&id("api")], []);
        assert_eq!(of(&states, &id("api")), SessionState::Running);
        assert_eq!(of(&states, &id("web")), SessionState::Done);
    }

    #[test]
    fn an_open_prompt_beats_a_turn() {
        let states = derive([&id("api"), &id("web")], [&id("api")]);
        assert_eq!(of(&states, &id("api")), SessionState::NeedsYou);
        assert_eq!(of(&states, &id("web")), SessionState::Running);
    }

    #[test]
    fn an_open_prompt_with_no_turn_still_needs_you() {
        let states = derive([], [&id("api")]);
        assert_eq!(of(&states, &id("api")), SessionState::NeedsYou);
    }

    #[test]
    fn changes_list_only_the_sessions_whose_state_moved() {
        let sent = derive([&id("api"), &id("web")], []);
        let now = derive([&id("web"), &id("docs")], [&id("web")]);
        let changed = changes(&sent, &now);
        let moved: Vec<(&str, SessionState)> = changed
            .iter()
            .map(|change| (change.session.0.as_str(), change.state))
            .collect();
        assert_eq!(
            moved,
            [
                ("api", SessionState::Done),
                ("docs", SessionState::Running),
                ("web", SessionState::NeedsYou),
            ]
        );
    }

    #[test]
    fn no_change_sends_nothing() {
        let states = derive([&id("api")], [&id("web")]);
        assert!(changes(&states, &states).is_empty());
    }
}
