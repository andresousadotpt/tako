use std::collections::BTreeMap;

use tako_protocol::types::{
    PullRequestsEnded, SessionId, SessionState, SessionStateChanged, WaitsFor,
};

pub type States = BTreeMap<SessionId, Standing>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Standing {
    pub state: SessionState,
    pub waits_for: Option<WaitsFor>,
    pub pull_requests_ended: Option<PullRequestsEnded>,
}

const RUNNING: Standing = Standing {
    state: SessionState::Running,
    waits_for: None,
    pull_requests_ended: None,
};

pub fn derive<'a>(
    in_turn: impl IntoIterator<Item = &'a SessionId>,
    asking: impl IntoIterator<Item = &'a SessionId>,
) -> States {
    let mut states = States::new();
    for session in in_turn {
        states.insert(session.clone(), RUNNING);
    }
    let prompts = asking
        .into_iter()
        .map(|session| (session, WaitsFor::Permission));
    add_waits(&mut states, prompts);
    states
}

pub fn add_waits<'a>(
    states: &mut States,
    waits: impl IntoIterator<Item = (&'a SessionId, WaitsFor)>,
) {
    for (session, waits_for) in waits {
        let standing = states.entry(session.clone()).or_default();
        let first = standing
            .waits_for
            .map_or(waits_for, |earlier| earlier.min(waits_for));
        standing.state = SessionState::NeedsYou;
        standing.waits_for = Some(first);
    }
}

pub fn add_ended_pull_requests(
    states: &mut States,
    ended: impl IntoIterator<Item = (SessionId, PullRequestsEnded)>,
) {
    for (session, ended) in ended {
        states.entry(session).or_default().pull_requests_ended = Some(ended);
    }
}

pub fn of(states: &States, session: &SessionId) -> Standing {
    states.get(session).cloned().unwrap_or_default()
}

pub fn changes(sent: &States, now: &States) -> Vec<SessionStateChanged> {
    let mut sessions: Vec<&SessionId> = sent.keys().chain(now.keys()).collect();
    sessions.sort();
    sessions.dedup();
    sessions
        .into_iter()
        .filter(|session| of(sent, session) != of(now, session))
        .map(|session| {
            let standing = of(now, session);
            SessionStateChanged {
                session: session.clone(),
                state: standing.state,
                waits_for: standing.waits_for,
                pull_requests_ended: standing.pull_requests_ended,
            }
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
        assert_eq!(of(&states, &id("api")).state, SessionState::Done);
    }

    #[test]
    fn an_arm_in_a_turn_makes_its_session_running() {
        let states = derive([&id("api")], []);
        assert_eq!(of(&states, &id("api")).state, SessionState::Running);
        assert_eq!(of(&states, &id("web")).state, SessionState::Done);
    }

    #[test]
    fn an_open_prompt_beats_a_turn() {
        let states = derive([&id("api"), &id("web")], [&id("api")]);
        assert_eq!(of(&states, &id("api")).state, SessionState::NeedsYou);
        assert_eq!(of(&states, &id("web")).state, SessionState::Running);
    }

    #[test]
    fn an_open_prompt_with_no_turn_still_needs_you() {
        let states = derive([], [&id("api")]);
        assert_eq!(of(&states, &id("api")).state, SessionState::NeedsYou);
    }

    #[test]
    fn a_prompt_comes_before_a_plan_and_a_plan_before_a_compare() {
        let mut states = derive([&id("web")], [&id("api")]);
        add_waits(
            &mut states,
            [
                (&id("api"), WaitsFor::Plan),
                (&id("web"), WaitsFor::Compare),
                (&id("web"), WaitsFor::Plan),
                (&id("docs"), WaitsFor::Compare),
            ],
        );
        for (session, waits_for) in [
            ("api", WaitsFor::Permission),
            ("web", WaitsFor::Plan),
            ("docs", WaitsFor::Compare),
        ] {
            let standing = of(&states, &id(session));
            assert_eq!(standing.state, SessionState::NeedsYou);
            assert_eq!(standing.waits_for, Some(waits_for));
        }
    }

    #[test]
    fn a_session_that_waits_for_something_else_is_a_change() {
        let sent = derive([], [&id("api")]);
        let mut now = States::new();
        add_waits(&mut now, [(&id("api"), WaitsFor::Plan)]);
        let changed = changes(&sent, &now);
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].waits_for, Some(WaitsFor::Plan));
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
