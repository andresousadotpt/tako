use std::any::Any;
use std::fmt::Debug;

#[cfg(target_os = "macos")]
mod macos;

pub type Held = Box<dyn Any + Send>;

pub trait Awake: Debug + Send + Sync {
    fn hold(&self, why: &str) -> Option<Held>;
}

#[derive(Debug)]
pub struct SystemAwake;

impl Awake for SystemAwake {
    #[cfg(target_os = "macos")]
    fn hold(&self, why: &str) -> Option<Held> {
        let held = macos::NoIdleSleep::start(why)?;
        Some(Box::new(held))
    }

    #[cfg(not(target_os = "macos"))]
    fn hold(&self, _: &str) -> Option<Held> {
        None
    }
}
