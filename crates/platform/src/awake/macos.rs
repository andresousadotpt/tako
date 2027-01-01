use core_foundation::base::TCFType;
use core_foundation::string::CFString;
use core_foundation_sys::string::CFStringRef;

const NO_IDLE_SLEEP: &str = "PreventUserIdleSystemSleep";
const ON: u32 = 255;
const WORKED: i32 = 0;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(
        kind: CFStringRef,
        level: u32,
        name: CFStringRef,
        id: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

pub struct NoIdleSleep(u32);

impl NoIdleSleep {
    pub fn start(why: &str) -> Option<NoIdleSleep> {
        let (kind, why) = (CFString::new(NO_IDLE_SLEEP), CFString::new(why));
        let mut id = 0;
        let made = unsafe {
            IOPMAssertionCreateWithName(
                kind.as_concrete_TypeRef(),
                ON,
                why.as_concrete_TypeRef(),
                &raw mut id,
            )
        };
        (made == WORKED).then_some(NoIdleSleep(id))
    }
}

impl Drop for NoIdleSleep {
    fn drop(&mut self) {
        unsafe { IOPMAssertionRelease(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn macos_lists(why: &str) -> bool {
        let listed = Command::new("/usr/bin/pmset")
            .args(["-g", "assertions"])
            .output()
            .unwrap();
        let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
        let mut lines = listed.lines();
        lines.any(|line| line.contains(NO_IDLE_SLEEP) && line.contains(why))
    }

    #[test]
    fn the_mac_stays_awake_until_its_dropped() {
        let why = format!("tako test {}", std::process::id());
        let held = NoIdleSleep::start(&why).unwrap();
        assert!(macos_lists(&why));
        drop(held);
        assert!(!macos_lists(&why));
    }
}
