use std::fmt::Debug;

use jiff::ZonedDateTime;

pub trait Clock: Debug + Send + Sync {
    fn now(&self) -> ZonedDateTime;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> ZonedDateTime {
        ZonedDateTime::now()
    }
}
