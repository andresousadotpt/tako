#[cfg(target_os = "macos")]
mod events;
#[cfg(target_os = "macos")]
mod guard;
#[cfg(target_os = "macos")]
mod hidden_window;
#[cfg(target_os = "macos")]
mod probe;
#[cfg(target_os = "macos")]
mod tests;

fn main() {
    #[cfg(target_os = "macos")]
    tests::run();
}
