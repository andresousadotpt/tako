use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tako_protocol::language_server::Language;

pub const MOST_SERVERS: usize = 4;
pub const MOST_FOR_RUST: usize = 2;
pub const CRASH_COUNTS_FOR: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ServerKey {
    pub folder: PathBuf,
    pub language: Language,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterCrash {
    StartAgain,
    GiveUp,
}

#[derive(Debug, Default)]
pub struct Pool {
    running: BTreeMap<ServerKey, Instant>,
    crashes: BTreeMap<ServerKey, Instant>,
}

impl Pool {
    pub fn admit(&mut self, key: &ServerKey, now: Instant) -> Option<ServerKey> {
        let one_too_many = if self.running.contains_key(key) {
            None
        } else {
            self.one_too_many(key.language)
        };
        if let Some(other) = &one_too_many {
            self.running.remove(other);
        }
        self.running.insert(key.clone(), now);
        one_too_many
    }

    fn one_too_many(&self, language: Language) -> Option<ServerKey> {
        let is_full = self.running.len() >= MOST_SERVERS;
        let kind_is_full =
            language == Language::Rust && self.count_of(Language::Rust) >= MOST_FOR_RUST;
        if !is_full && !kind_is_full {
            return None;
        }
        self.unused_for_longest(|key| key.language == language)
            .or_else(|| self.unused_for_longest(|_| true))
    }

    fn count_of(&self, language: Language) -> usize {
        self.running
            .keys()
            .filter(|key| key.language == language)
            .count()
    }

    fn unused_for_longest(&self, is_one: impl Fn(&ServerKey) -> bool) -> Option<ServerKey> {
        self.running
            .iter()
            .filter(|(key, _)| is_one(key))
            .min_by_key(|(_, last_use)| **last_use)
            .map(|(key, _)| key.clone())
    }

    pub fn used(&mut self, key: &ServerKey, now: Instant) {
        if let Some(last_use) = self.running.get_mut(key) {
            *last_use = now;
        }
    }

    pub fn unused_since(&self, key: &ServerKey) -> Option<Instant> {
        self.running.get(key).copied()
    }

    pub fn left(&mut self, key: &ServerKey) {
        self.running.remove(key);
    }

    pub fn crashed(&mut self, key: &ServerKey, now: Instant) -> AfterCrash {
        let before = self.crashes.insert(key.clone(), now);
        let is_second =
            before.is_some_and(|before| now.saturating_duration_since(before) < CRASH_COUNTS_FOR);
        if is_second {
            AfterCrash::GiveUp
        } else {
            AfterCrash::StartAgain
        }
    }

    pub fn forget_crashes(&mut self, key: &ServerKey) {
        self.crashes.remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn key(language: Language, name: &str) -> ServerKey {
        ServerKey {
            folder: PathBuf::from("/repos").join(name),
            language,
        }
    }

    fn rust(name: &str) -> ServerKey {
        key(Language::Rust, name)
    }

    fn typescript(name: &str) -> ServerKey {
        key(Language::Typescript, name)
    }

    fn pool_with(keys: &[ServerKey]) -> (Pool, Instant) {
        let mut pool = Pool::default();
        let mut now = Instant::now();
        for key in keys {
            assert_eq!(pool.admit(key, now), None);
            now += MINUTE;
        }
        (pool, now)
    }

    #[test]
    fn a_fifth_server_stops_the_one_of_its_kind_unused_for_longest() {
        let four = ["a", "b", "c", "d"].map(typescript);
        let (mut pool, now) = pool_with(&four);
        pool.used(&typescript("a"), now);
        assert_eq!(
            pool.admit(&typescript("e"), now + MINUTE),
            Some(typescript("b"))
        );
        assert_eq!(pool.unused_since(&typescript("b")), None);
    }

    #[test]
    fn a_fifth_server_of_a_new_kind_stops_the_one_unused_for_longest() {
        let (mut pool, now) = pool_with(&["a", "b", "c", "d"].map(typescript));
        assert_eq!(pool.admit(&rust("a"), now), Some(typescript("a")));
    }

    #[test]
    fn a_third_server_for_rust_stops_another_one_for_rust() {
        let (mut pool, now) = pool_with(&[typescript("a"), rust("a"), rust("b")]);
        assert_eq!(pool.admit(&rust("c"), now), Some(rust("a")));
        assert!(pool.unused_since(&typescript("a")).is_some());
    }

    #[test]
    fn a_server_that_left_makes_room() {
        let (mut pool, now) = pool_with(&[rust("a"), rust("b")]);
        pool.left(&rust("a"));
        assert_eq!(pool.admit(&rust("c"), now), None);
    }

    #[test]
    fn a_server_with_a_place_keeps_it() {
        let (mut pool, now) = pool_with(&[rust("a"), rust("b")]);
        assert_eq!(pool.admit(&rust("b"), now), None);
        assert_eq!(pool.unused_since(&rust("b")), Some(now));
    }

    #[test]
    fn only_the_second_crash_in_ten_minutes_gives_up() {
        let (mut pool, now) = pool_with(&[rust("a")]);
        assert_eq!(pool.crashed(&rust("a"), now), AfterCrash::StartAgain);
        let soon = now + 9 * MINUTE;
        assert_eq!(pool.crashed(&rust("a"), soon), AfterCrash::GiveUp);
        assert_eq!(pool.crashed(&rust("b"), soon), AfterCrash::StartAgain);
    }

    #[test]
    fn ten_minutes_without_a_crash_clear_the_count() {
        let (mut pool, now) = pool_with(&[rust("a")]);
        pool.crashed(&rust("a"), now);
        let later = now + CRASH_COUNTS_FOR;
        assert_eq!(pool.crashed(&rust("a"), later), AfterCrash::StartAgain);
    }

    #[test]
    fn a_stop_by_tako_isnt_a_crash() {
        let (mut pool, now) = pool_with(&[rust("a")]);
        pool.left(&rust("a"));
        pool.admit(&rust("a"), now);
        assert_eq!(pool.crashed(&rust("a"), now), AfterCrash::StartAgain);
    }

    #[test]
    fn trying_again_gives_the_restart_back() {
        let (mut pool, now) = pool_with(&[rust("a")]);
        pool.crashed(&rust("a"), now);
        pool.forget_crashes(&rust("a"));
        assert_eq!(pool.crashed(&rust("a"), now), AfterCrash::StartAgain);
    }
}
