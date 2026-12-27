use std::fmt::Debug;

pub trait PowerMode: Debug + Send + Sync {
    fn is_low(&self) -> bool;
}

#[derive(Debug)]
pub struct SystemPowerMode;

impl PowerMode for SystemPowerMode {
    #[cfg(target_os = "macos")]
    fn is_low(&self) -> bool {
        objc2_foundation::NSProcessInfo::processInfo().isLowPowerModeEnabled()
    }

    #[cfg(not(target_os = "macos"))]
    fn is_low(&self) -> bool {
        false
    }
}
