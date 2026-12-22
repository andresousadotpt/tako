mod frames;
mod keys;
pub mod start;
pub mod typing;
#[cfg(all(test, target_os = "macos"))]
mod typing_speed;

use std::process;

type Measured<T = ()> = Result<T, String>;

fn fail(what: &str, error: &str) -> ! {
    eprintln!("tako-app: can't measure {what}: {error}");
    process::exit(1);
}
