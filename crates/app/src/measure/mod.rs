mod frames;
pub mod keys;
#[cfg(all(test, target_os = "macos"))]
mod palette_typing_speed;
pub mod start;
pub mod terminal;
pub mod typing;
#[cfg(all(test, target_os = "macos"))]
mod typing_speed;

use std::process;

use gpui::WindowOptions;

type Measured<T = ()> = Result<T, String>;

fn fail(what: &str, error: &str) -> ! {
    eprintln!("tako-app: can't measure {what}: {error}");
    process::exit(1);
}

fn at_full_speed_without_focus(options: WindowOptions) -> WindowOptions {
    WindowOptions {
        inactive_frame_interval: None,
        ..options
    }
}
