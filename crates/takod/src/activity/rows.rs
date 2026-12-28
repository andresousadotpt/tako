use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;
use tako_protocol::activity::{ActivityRow, EndedTurn, HowItEnded, TurnState};
use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::seen::Seen;
use crate::index::create_private_folder;
use crate::json_lines;
use crate::sessions::SESSIONS;
use crate::timestamp;

const FILE: &str = "activity.jsonl";
const BETWEEN_UPDATES: Duration = Duration::from_millis(250);
const TAKOD_STOPPED: &str = "takod stopped.";

type Rows = BTreeMap<u32, ActivityRow>;

pub struct Activity {
    sessions: PathBuf,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    rows: HashMap<SessionId, Rows>,
    in_turn: HashMap<ArmId, InTurn>,
}

struct InTurn {
    session: SessionId,
    turn: u32,
    seen: Seen,
    sent_at: Instant,
    is_to_be_sent: bool,
}

pub struct Began {
    pub session: SessionId,
    pub arm: ArmId,
    pub arm_file: Option<String>,
    pub name: String,
    pub repo: RepoId,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Send {
    Nothing,
    Now(Box<ActivityRow>),
    After(Duration),
}

impl Activity {
    pub fn new(home: &Path) -> Activity {
        Activity {
            sessions: home.join(SESSIONS),
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn path(&self, session: &SessionId) -> PathBuf {
        self.sessions.join(&session.0).join(FILE)
    }

    fn save(&self, session: &SessionId, row: &ActivityRow) {
        let path = self.path(session);
        let folder = path.parent().map_or(Ok(()), create_private_folder);
        if let Err(error) = folder.and_then(|()| json_lines::append(&path, row)) {
            tracing::warn!(%error, %session, "can't save what an arm did");
        }
    }

    pub fn list(&self, session: &SessionId) -> Vec<ActivityRow> {
        let mut state = self.state();
        let rows = state.rows_of(session, &self.path(session));
        rows.values().cloned().collect()
    }

    pub fn began(&self, began: Began, now: Instant) -> ActivityRow {
        let mut state = self.state();
        let goes_on = state.in_turn.get(&began.arm).map(|own| own.turn);
        let rows = state.rows_of(&began.session, &self.path(&began.session));
        if let Some(row) = goes_on.and_then(|turn| rows.get(&turn)) {
            return row.clone();
        }
        let turn = rows.keys().next_back().map_or(1, |last| last + 1);
        let row = ActivityRow {
            turn,
            at: timestamp::now_in_seconds(),
            arm: began.arm.clone(),
            arm_file: began.arm_file,
            name: began.name,
            repos: vec![began.repo],
            actions: 0,
            state: TurnState::Works { does: None },
        };
        rows.insert(turn, row.clone());
        self.save(&began.session, &row);
        let in_turn = InTurn {
            session: began.session,
            turn,
            seen: Seen::default(),
            sent_at: now,
            is_to_be_sent: false,
        };
        state.in_turn.insert(began.arm, in_turn);
        row
    }

    pub fn saw(&self, arm: &ArmId, update: &Value, now: Instant) -> Send {
        let mut state = self.state();
        let Some(own) = state.in_turn.get_mut(arm) else {
            return Send::Nothing;
        };
        if !own.seen.add(update) || own.is_to_be_sent {
            return Send::Nothing;
        }
        let wait = BETWEEN_UPDATES.saturating_sub(now.duration_since(own.sent_at));
        if !wait.is_zero() {
            own.is_to_be_sent = true;
            return Send::After(wait);
        }
        match state.newest_of(arm, now) {
            Some(row) => Send::Now(Box::new(row)),
            None => Send::Nothing,
        }
    }

    pub fn newest_of(&self, arm: &ArmId, now: Instant) -> Option<ActivityRow> {
        self.state().newest_of(arm, now)
    }

    pub fn ended(
        &self,
        arm: &ArmId,
        ended: impl FnOnce(&SessionId, &Seen) -> (EndedTurn, Option<Vec<RepoId>>),
    ) -> Option<(SessionId, ActivityRow)> {
        let own = self.state().in_turn.remove(arm)?;
        let (turn, repos) = ended(&own.session, &own.seen);
        let mut state = self.state();
        let row = state.rows.get_mut(&own.session)?.get_mut(&own.turn)?;
        row.at = timestamp::now_in_seconds();
        row.actions = own.seen.actions();
        row.state = TurnState::Ended(turn);
        if let Some(repos) = repos.filter(|repos| !repos.is_empty()) {
            row.repos = repos;
        }
        self.save(&own.session, row);
        Some((own.session, row.clone()))
    }

    pub fn forget(&self, session: &SessionId) {
        let mut state = self.state();
        state.rows.remove(session);
        state.in_turn.retain(|_, own| own.session != *session);
    }
}

impl State {
    fn rows_of(&mut self, session: &SessionId, path: &Path) -> &mut Rows {
        let read = || read(path);
        self.rows.entry(session.clone()).or_insert_with(read)
    }

    fn newest_of(&mut self, arm: &ArmId, now: Instant) -> Option<ActivityRow> {
        let own = self.in_turn.get_mut(arm)?;
        own.sent_at = now;
        own.is_to_be_sent = false;
        let row = self.rows.get_mut(&own.session)?.get_mut(&own.turn)?;
        row.actions = own.seen.actions();
        row.state = TurnState::Works {
            does: own.seen.title(),
        };
        Some(row.clone())
    }
}

fn read(path: &Path) -> Rows {
    let lines = match json_lines::read_after::<ActivityRow>(path, 0) {
        Ok(added) => added.lines,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            tracing::warn!(%error, "can't read what the arms did");
            Vec::new()
        }
    };
    let mut rows: Rows = lines.into_iter().map(|row| (row.turn, row)).collect();
    for row in rows.values_mut() {
        if let TurnState::Works { .. } = row.state {
            row.state = TurnState::Ended(cut_off());
        }
    }
    rows
}

fn cut_off() -> EndedTurn {
    EndedTurn {
        how: HowItEnded::Failed,
        files_read: 0,
        changed: None,
        says: Some(TAKOD_STOPPED.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;

    use super::*;

    fn session() -> SessionId {
        SessionId("api".to_string())
    }

    fn writer() -> ArmId {
        ArmId("codex-1".to_string())
    }

    fn home() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(SESSIONS)).unwrap();
        home
    }

    fn began(arm: &ArmId) -> Began {
        Began {
            session: session(),
            arm: arm.clone(),
            arm_file: Some("writer".to_string()),
            name: "Writer".to_string(),
            repo: RepoId("github.com/acme/api".to_string()),
        }
    }

    fn done() -> EndedTurn {
        EndedTurn {
            how: HowItEnded::Done,
            files_read: 0,
            changed: None,
            says: Some("Added retry.".to_string()),
        }
    }

    fn call(id: u32) -> Value {
        json!({"sessionUpdate": "tool_call", "toolCallId": id.to_string(), "title": format!("Edit {id}")})
    }

    #[test]
    fn the_rows_are_the_same_after_a_restart() {
        let home = home();
        let activity = Activity::new(home.path());
        for _ in 0..2 {
            activity.began(began(&writer()), Instant::now());
            activity.saw(&writer(), &call(1), Instant::now());
            activity.ended(&writer(), |_, _| (done(), None));
        }
        let before = activity.list(&session());
        assert_eq!(
            before.iter().map(|row| row.turn).collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(before[0].actions, 1);
        assert_eq!(Activity::new(home.path()).list(&session()), before);
    }

    #[test]
    fn a_turn_that_takod_didnt_see_end_has_failed() {
        let home = home();
        let activity = Activity::new(home.path());
        activity.began(began(&writer()), Instant::now());
        let after = Activity::new(home.path());
        assert_eq!(after.list(&session())[0].state, TurnState::Ended(cut_off()));
        assert_eq!(after.began(began(&writer()), Instant::now()).turn, 2);
    }

    #[test]
    fn a_turn_that_goes_on_after_a_pause_keeps_its_row() {
        let home = home();
        let activity = Activity::new(home.path());
        let first = activity.began(began(&writer()), Instant::now());
        let later = activity.began(began(&writer()), Instant::now());
        assert_eq!(first, later);
        assert_eq!(activity.list(&session()).len(), 1);
    }

    #[test]
    fn many_actions_reach_the_app_as_a_few() {
        let home = home();
        let activity = Activity::new(home.path());
        let start = Instant::now();
        activity.began(began(&writer()), start);
        let soon = start + Duration::from_millis(100);
        let wait = Duration::from_millis(150);
        assert_eq!(activity.saw(&writer(), &call(1), soon), Send::After(wait));
        assert_eq!(activity.saw(&writer(), &call(2), soon), Send::Nothing);
        let row = activity
            .newest_of(&writer(), start + BETWEEN_UPDATES)
            .unwrap();
        assert_eq!(row.actions, 2);
        let does = Some("Edit 2".to_string());
        assert_eq!(row.state, TurnState::Works { does });
        let later = start + BETWEEN_UPDATES * 2;
        let sent = activity.saw(&writer(), &call(3), later);
        assert!(matches!(sent, Send::Now(row) if row.actions == 3));
    }

    #[test]
    fn two_arms_have_their_own_rows() {
        let home = home();
        let activity = Activity::new(home.path());
        let tester = ArmId("codex-2".to_string());
        activity.began(began(&writer()), Instant::now());
        activity.began(began(&tester), Instant::now());
        activity.ended(&writer(), |_, _| (done(), None));
        let rows = activity.list(&session());
        assert_eq!(rows[0].state, TurnState::Ended(done()));
        assert_eq!(rows[1].state, TurnState::Works { does: None });
        assert!(activity.ended(&writer(), |_, _| (done(), None)).is_none());
    }
}
