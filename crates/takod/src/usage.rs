mod log;
mod totals;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use tako_protocol::arm::ArmId;
use tako_protocol::types::SessionId;
use tako_protocol::usage::{ArmUsage, ContextUse, UsageLogSumResult};

use crate::timestamp;
use log::{Line, UsageLog};
use totals::{ArmKey, Totals};

pub use totals::DATABASE_FILE;

const LOG_FOLDER: &str = "usage";

pub struct Usage {
    log: UsageLog,
    cache: PathBuf,
    counted: OnceLock<Mutex<Counted>>,
}

struct Counted {
    totals: Option<Totals>,
    arms: HashMap<ArmKey, ArmUsage>,
}

#[derive(Debug, Clone)]
pub struct Turn {
    pub session: SessionId,
    pub arm: ArmId,
    pub agent: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub tokens: Option<u64>,
}

impl Usage {
    pub fn new(home: &Path, cache: &Path) -> Usage {
        Usage {
            log: UsageLog::new(home.join(LOG_FOLDER)),
            cache: cache.to_path_buf(),
            counted: OnceLock::new(),
        }
    }

    pub fn read_the_log(&self) {
        drop(self.counted());
    }

    fn counted(&self) -> MutexGuard<'_, Counted> {
        self.counted
            .get_or_init(|| Mutex::new(Counted::from_disk(&self.log, &self.cache)))
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn of(&self, session: &SessionId, arm: &ArmId) -> Option<ArmUsage> {
        let key = (session.clone(), arm.clone());
        self.counted().arms.get(&key).copied()
    }

    pub fn set_context(&self, session: &SessionId, arm: &ArmId, context: ContextUse) -> ArmUsage {
        let mut counted = self.counted();
        let usage = counted.arm(session, arm);
        usage.context = Some(context);
        *usage
    }

    pub fn empty_the_context(&self, session: &SessionId, arm: &ArmId) {
        let key = (session.clone(), arm.clone());
        let mut counted = self.counted();
        if let Some(usage) = counted.arms.get_mut(&key) {
            usage.context = None;
            if usage.tokens.is_none() {
                counted.arms.remove(&key);
            }
        }
    }

    pub fn turn_ended(&self, turn: Turn) -> ArmUsage {
        let mut counted = self.counted();
        let arm = counted.arm(&turn.session, &turn.arm);
        arm.tokens = add(arm.tokens, turn.tokens);
        let usage = *arm;
        let line = turn.line(usage.context);
        if let Err(error) = self.log.append(&line) {
            tracing::warn!(%error, "can't write the usage log");
        }
        counted.catch_up(&self.log);
        usage
    }

    pub fn since(&self, at: i64) -> UsageLogSumResult {
        let counted = self.counted();
        let sum = counted.totals.as_ref().map(|totals| totals.since(at));
        sum.unwrap_or_else(|| Ok(UsageLogSumResult::default()))
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "can't sum the usage log");
                UsageLogSumResult::default()
            })
    }
}

impl Counted {
    fn from_disk(log: &UsageLog, cache: &Path) -> Counted {
        let totals = Totals::open(cache)
            .inspect_err(|error| tracing::warn!(%error, "can't count the tokens used"))
            .ok();
        let mut counted = Counted {
            totals,
            arms: HashMap::new(),
        };
        counted.catch_up(log);
        counted.arms = counted.read_arms();
        counted
    }

    fn read_arms(&self) -> HashMap<ArmKey, ArmUsage> {
        let Some(totals) = &self.totals else {
            return HashMap::new();
        };
        totals.arms().unwrap_or_else(|error| {
            tracing::warn!(%error, "can't read the tokens each arm used");
            HashMap::new()
        })
    }

    fn catch_up(&mut self, log: &UsageLog) {
        if let Some(totals) = &mut self.totals
            && let Err(error) = totals.catch_up(log)
        {
            tracing::warn!(%error, "can't add up the usage log");
        }
    }

    fn arm(&mut self, session: &SessionId, arm: &ArmId) -> &mut ArmUsage {
        self.arms.entry((session.clone(), arm.clone())).or_default()
    }
}

impl Turn {
    fn line(self, context: Option<ContextUse>) -> Line {
        Line {
            at: timestamp::now_in_seconds(),
            session: self.session,
            arm: self.arm,
            agent: self.agent,
            model: self.model,
            effort: self.effort,
            bot: None,
            tokens: self.tokens,
            used: context.map(|context| context.used),
            size: context.map(|context| context.size),
        }
    }
}

fn add(before: Option<u64>, turn: Option<u64>) -> Option<u64> {
    match (before, turn) {
        (Some(before), Some(turn)) => Some(before.saturating_add(turn)),
        (one, other) => one.or(other),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    struct Folders {
        temp: tempfile::TempDir,
    }

    impl Folders {
        fn new() -> Folders {
            let temp = tempfile::tempdir().unwrap();
            fs::create_dir_all(temp.path().join("home/usage")).unwrap();
            Folders { temp }
        }

        fn cache(&self) -> PathBuf {
            self.temp.path().join("cache")
        }

        fn open(&self) -> Usage {
            Usage::new(&self.temp.path().join("home"), &self.cache())
        }
    }

    fn session() -> SessionId {
        SessionId("api-2".to_string())
    }

    fn writer() -> ArmId {
        ArmId("codex-1".to_string())
    }

    fn turn(agent: &str, arm: ArmId, tokens: Option<u64>) -> Turn {
        Turn {
            session: session(),
            arm,
            agent: agent.to_string(),
            model: None,
            effort: None,
            tokens,
        }
    }

    fn by_agent(usage: &Usage) -> Vec<(String, Option<u64>)> {
        let agents = usage.since(0).agents.into_iter();
        agents.map(|used| (used.name, used.tokens)).collect()
    }

    const CONTEXT: ContextUse = ContextUse {
        used: 84_210,
        size: 200_000,
    };

    #[test]
    fn turns_add_up_and_come_back_when_the_cache_is_gone() {
        let folders = Folders::new();
        let usage = folders.open();
        usage.set_context(&session(), &writer(), CONTEXT);
        usage.turn_ended(turn("codex", writer(), Some(100)));
        usage.turn_ended(turn("codex", writer(), Some(20)));
        usage.turn_ended(turn(
            "claude-code",
            ArmId("ghost_prediction".to_string()),
            Some(500),
        ));
        let expected = ArmUsage {
            context: Some(CONTEXT),
            tokens: Some(120),
        };
        let agents = [
            ("claude-code".to_string(), Some(500)),
            ("codex".to_string(), Some(120)),
        ];
        assert_eq!(usage.of(&session(), &writer()), Some(expected));
        assert_eq!(by_agent(&usage), agents);
        drop(usage);
        assert_eq!(folders.open().of(&session(), &writer()), Some(expected));
        fs::remove_dir_all(folders.cache()).unwrap();
        let rebuilt = folders.open();
        assert_eq!(rebuilt.of(&session(), &writer()), Some(expected));
        assert_eq!(by_agent(&rebuilt), agents);
    }

    #[test]
    fn an_agent_that_reports_nothing_stays_in_the_list() {
        let folders = Folders::new();
        let usage = folders.open();
        assert_eq!(usage.of(&session(), &writer()), None);
        let after = usage.turn_ended(turn("my-agent", writer(), None));
        assert_eq!(after, ArmUsage::default());
        assert_eq!(by_agent(&usage), [("my-agent".to_string(), None)]);
    }

    #[test]
    fn a_number_no_agent_can_mean_breaks_nothing() {
        let folders = Folders::new();
        let usage = folders.open();
        usage.turn_ended(turn("my-agent", writer(), Some(u64::MAX)));
        usage.turn_ended(turn("my-agent", writer(), Some(u64::MAX)));
        usage.turn_ended(turn("codex", writer(), Some(5)));
        let agents = by_agent(&usage);
        assert_eq!(agents[1], ("codex".to_string(), Some(5)));
    }

    #[test]
    fn turns_before_the_time_you_ask_for_stay_out() {
        let folders = Folders::new();
        let usage = folders.open();
        usage.turn_ended(turn("codex", writer(), Some(100)));
        let next_year = time::OffsetDateTime::now_utc().unix_timestamp() + 31_536_000;
        assert_eq!(usage.since(next_year), UsageLogSumResult::default());
    }

    #[test]
    fn a_log_that_got_shorter_is_counted_again() {
        let folders = Folders::new();
        let usage = folders.open();
        usage.turn_ended(turn("codex", writer(), Some(100)));
        usage.turn_ended(turn("codex", writer(), Some(20)));
        drop(usage);
        let log = UsageLog::new(folders.temp.path().join("home/usage"));
        let file = log.files().unwrap().remove(0);
        let text = fs::read_to_string(&file).unwrap();
        fs::write(&file, format!("{}\n", text.lines().next().unwrap())).unwrap();
        assert_eq!(
            by_agent(&folders.open()),
            [("codex".to_string(), Some(100))]
        );
    }

    #[test]
    fn a_broken_database_is_built_again() {
        let folders = Folders::new();
        let usage = folders.open();
        usage.turn_ended(turn("codex", writer(), Some(100)));
        drop(usage);
        fs::write(folders.cache().join(DATABASE_FILE), "not a database").unwrap();
        assert_eq!(
            by_agent(&folders.open()),
            [("codex".to_string(), Some(100))]
        );
    }
}
