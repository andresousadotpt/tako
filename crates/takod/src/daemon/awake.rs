use std::sync::{Mutex, PoisonError};

use tako_platform::awake::Held;

use super::{Daemon, Work};

const WHY: &str = "tako: an arm or a bot works";

#[derive(Default)]
pub struct StaysAwake(Mutex<Option<Held>>);

impl Work {
    fn keeps_the_mac_awake(self) -> bool {
        self.arms > 0 || self.bots > 0
    }
}

impl Daemon {
    pub(super) fn stay_awake_for(&self, work: Work) {
        let mut held = self.awake.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !work.keeps_the_mac_awake() {
            *held = None;
        } else if held.is_none() {
            *held = self.config.awake.hold(WHY);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use tako_platform::awake::Awake;

    use super::*;
    use crate::config::Config;

    #[derive(Debug, Default)]
    struct Counts(Arc<AtomicU32>);

    struct One(Arc<AtomicU32>);

    impl Drop for One {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }

    impl Awake for Counts {
        fn hold(&self, _: &str) -> Option<Held> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Some(Box::new(One(Arc::clone(&self.0))))
        }
    }

    #[test]
    fn the_mac_stays_awake_while_an_arm_or_a_bot_works() {
        let held = Arc::new(AtomicU32::new(0));
        let mut config = Config::new(PathBuf::from("/unused"));
        config.awake = Arc::new(Counts(Arc::clone(&held)));
        let daemon = Daemon::new(config);
        let while_it = |arms: u32, bots: u32, schedules: u32| {
            daemon.stay_awake_for(Work {
                arms,
                bots,
                schedules,
                ..Work::default()
            });
            held.load(Ordering::Relaxed)
        };
        assert_eq!(while_it(1, 0, 0), 1);
        assert_eq!(while_it(1, 1, 0), 1);
        assert_eq!(while_it(0, 1, 0), 1);
        assert_eq!(while_it(0, 0, 1), 0);
    }
}
