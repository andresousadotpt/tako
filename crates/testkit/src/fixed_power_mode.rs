use std::sync::atomic::{AtomicBool, Ordering};

use tako_platform::power::PowerMode;

#[derive(Debug, Default)]
pub struct FixedPowerMode {
    is_low: AtomicBool,
}

impl FixedPowerMode {
    pub fn set_low(&self, is_low: bool) {
        self.is_low.store(is_low, Ordering::Relaxed);
    }
}

impl PowerMode for FixedPowerMode {
    fn is_low(&self) -> bool {
        self.is_low.load(Ordering::Relaxed)
    }
}
