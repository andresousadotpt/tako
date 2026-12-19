use std::backtrace::Backtrace;
use std::env;
use std::panic::{self, PanicHookInfo};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::thread;

use crate::folder;
use crate::program::Program;
use crate::report::CrashReport;

pub const FORCE_PANIC_VARIABLE: &str = "TAKO_FORCE_PANIC";

type KnownValues = Box<dyn Fn() -> Vec<String> + Send + Sync>;

struct Reporter {
    program: Program,
    home: PathBuf,
}

static REPORTER: OnceLock<Reporter> = OnceLock::new();
static KNOWN_VALUES: OnceLock<KnownValues> = OnceLock::new();

pub fn install(program: Program) {
    let Some(home) = tako_protocol::home::tako_home() else {
        tracing::warn!("no tako home, so crashes leave no report");
        return;
    };
    if REPORTER.set(Reporter { program, home }).is_err() {
        return;
    }
    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        report_panic(info);
        default_hook(info);
    }));
}

pub fn redact_values_from(known_values: impl Fn() -> Vec<String> + Send + Sync + 'static) {
    if KNOWN_VALUES.set(Box::new(known_values)).is_err() {
        tracing::warn!("the crash handler already has a source of secret values");
    }
}

#[track_caller]
pub fn panic_if_asked() {
    if let Some(message) = env::var_os(FORCE_PANIC_VARIABLE) {
        panic!("{}", message.to_string_lossy());
    }
}

fn report_panic(info: &PanicHookInfo) {
    let Some(reporter) = REPORTER.get() else {
        return;
    };
    let report = CrashReport::new(reporter.program, panic_trace(info))
        .scrubbed(&known_values(), env::home_dir().as_deref());
    match folder::save(&reporter.home, &report) {
        Ok(path) => tracing::error!(report = %path.display(), "crashed"),
        Err(error) => tracing::error!(%error, "crashed, and can't write the crash report"),
    }
}

fn known_values() -> Vec<String> {
    KNOWN_VALUES
        .get()
        .map(|source| source())
        .unwrap_or_default()
}

fn panic_trace(info: &PanicHookInfo) -> String {
    let current = thread::current();
    let thread_name = current.name().unwrap_or("unnamed");
    let location = info
        .location()
        .map(|location| format!(" at {location}"))
        .unwrap_or_default();
    let message = info.payload_as_str().unwrap_or("no message");
    format!(
        "Thread '{thread_name}' panicked{location}:\n{message}\n\nStack trace:\n{}",
        Backtrace::force_capture()
    )
}
