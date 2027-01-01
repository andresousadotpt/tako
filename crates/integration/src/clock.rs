use std::sync::{Arc, Mutex};

use jiff::ZonedDateTime;
use takod::Clock;

#[derive(Debug)]
pub struct FakeClock(Mutex<ZonedDateTime>);

impl Clock for FakeClock {
    fn now(&self) -> ZonedDateTime {
        self.0.lock().unwrap().clone()
    }
}

impl FakeClock {
    pub fn at(text: &str) -> Arc<FakeClock> {
        Arc::new(FakeClock(Mutex::new(time(text))))
    }

    pub fn set(&self, text: &str) {
        *self.0.lock().unwrap() = time(text);
    }
}

fn time(text: &str) -> ZonedDateTime {
    text.parse().unwrap()
}
