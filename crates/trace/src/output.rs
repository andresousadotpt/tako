use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;

use tracing_appender::non_blocking::{NonBlocking, WorkerGuard};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

use crate::folder;
use crate::tracy;

pub const FILTER_VARIABLE: &str = "TAKO_LOG";
pub const DEFAULT_FILTER: &str = "info";
pub const KEPT_LOG_FILES: usize = 7;
const LOG_SUFFIX: &str = "log";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Stderr,
    LogsFolder,
}

#[must_use = "logs stop when the guard drops"]
pub struct TraceGuard {
    _writer: WorkerGuard,
}

pub fn init(program: &str, output: Output) -> TraceGuard {
    let (writer, guard, folder_error) = match output {
        Output::Stderr => stderr_writer(),
        Output::LogsFolder => logs_folder_writer(program),
    };
    let installed = tracing_subscriber::registry()
        .with(filter())
        .with(fmt::layer().with_writer(writer))
        .with(tracy::layer())
        .try_init();
    if let Err(error) = installed {
        eprintln!("{program}: can't start tracing: {error}");
    }
    if let Some(error) = folder_error {
        tracing::warn!(%error, "can't write to the logs folder, so logs go to stderr");
    }
    TraceGuard { _writer: guard }
}

fn filter() -> EnvFilter {
    EnvFilter::try_from_env(FILTER_VARIABLE).unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER))
}

type FolderError = Box<dyn Error>;

fn stderr_writer() -> (NonBlocking, WorkerGuard, Option<FolderError>) {
    let (writer, guard) = tracing_appender::non_blocking(io::stderr());
    (writer, guard, None)
}

fn logs_folder_writer(program: &str) -> (NonBlocking, WorkerGuard, Option<FolderError>) {
    let Some(folder) = folder::logs_folder() else {
        return stderr_writer();
    };
    match daily_log_files(program, &folder) {
        Ok(files) => {
            let (writer, guard) = tracing_appender::non_blocking(files);
            (writer, guard, None)
        }
        Err(error) => {
            let (writer, guard, _) = stderr_writer();
            (writer, guard, Some(error))
        }
    }
}

fn daily_log_files(program: &str, folder: &Path) -> Result<RollingFileAppender, FolderError> {
    fs::create_dir_all(folder)?;
    let files = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(program)
        .filename_suffix(LOG_SUFFIX)
        .max_log_files(KEPT_LOG_FILES)
        .build(folder)?;
    Ok(files)
}

#[cfg(test)]
mod tests {
    use tako_testkit::TempHome;

    use super::*;

    #[test]
    fn log_files_go_in_the_folder_with_the_program_name() {
        let home = TempHome::new();
        let folder = home.path().join("logs");
        let files = daily_log_files("takod", &folder).unwrap();
        drop(files);
        let names: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 1);
        assert!(names[0].starts_with("takod."));
        assert!(names[0].ends_with(".log"));
    }
}
