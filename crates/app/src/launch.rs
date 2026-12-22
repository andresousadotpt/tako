use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

const QUIT_AFTER: &str = "--quit-after";
const BACKGROUND: &str = "--background";
const MEASURE_START: &str = "--measure-start";
const MEASURE_START_WINDOW: &str = "--measure-start-window";
const MEASURE_TYPING: &str = "--measure-typing";
const MEASURE_TERMINAL: &str = "--measure-terminal";
const PARTS_SHEET: &str = "--parts-sheet";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartMeasure {
    NoDraw,
    Window,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Launch {
    pub quit_after: Option<Duration>,
    pub background: bool,
    pub measure_start: Option<StartMeasure>,
    pub measure_typing: Option<PathBuf>,
    pub measure_terminal: bool,
    pub parts_sheet: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LaunchError {
    MissingSeconds,
    MissingFile,
    BadSeconds(String),
    DevBuildOnly(&'static str),
}

impl fmt::Display for LaunchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchError::MissingSeconds => {
                write!(formatter, "{QUIT_AFTER} needs a number of seconds")
            }
            LaunchError::MissingFile => write!(formatter, "{MEASURE_TYPING} needs a file"),
            LaunchError::BadSeconds(value) => {
                write!(formatter, "{QUIT_AFTER} needs whole seconds, not {value}")
            }
            LaunchError::DevBuildOnly(flag) => {
                write!(formatter, "{flag} works only in a dev build")
            }
        }
    }
}

impl Launch {
    pub fn from_args(
        args: impl IntoIterator<Item = String>,
        dev_build: bool,
    ) -> Result<Launch, LaunchError> {
        let mut launch = Launch::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                QUIT_AFTER => launch.quit_after = Some(read_seconds(args.next(), dev_build)?),
                BACKGROUND => launch.background = dev_only(BACKGROUND, dev_build)?,
                MEASURE_START => launch.measure_start = Some(StartMeasure::NoDraw),
                MEASURE_START_WINDOW => launch.measure_start = Some(StartMeasure::Window),
                MEASURE_TYPING => launch.measure_typing = Some(read_file(args.next())?),
                MEASURE_TERMINAL => launch.measure_terminal = true,
                PARTS_SHEET => launch.parts_sheet = dev_only(PARTS_SHEET, dev_build)?,
                _ => {}
            }
        }
        Ok(launch)
    }
}

fn dev_only(flag: &'static str, dev_build: bool) -> Result<bool, LaunchError> {
    match dev_build {
        true => Ok(true),
        false => Err(LaunchError::DevBuildOnly(flag)),
    }
}

fn read_file(value: Option<String>) -> Result<PathBuf, LaunchError> {
    value.map(PathBuf::from).ok_or(LaunchError::MissingFile)
}

fn read_seconds(value: Option<String>, dev_build: bool) -> Result<Duration, LaunchError> {
    dev_only(QUIT_AFTER, dev_build)?;
    let value = value.ok_or(LaunchError::MissingSeconds)?;
    value
        .parse()
        .map(Duration::from_secs)
        .map_err(|_| LaunchError::BadSeconds(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], dev_build: bool) -> Result<Launch, LaunchError> {
        Launch::from_args(args.iter().map(|arg| arg.to_string()), dev_build)
    }

    #[test]
    fn no_flags_means_no_quit() {
        assert_eq!(parse(&[], true), Ok(Launch::default()));
    }

    #[test]
    fn quit_after_reads_whole_seconds() {
        let launch = parse(&["--quit-after", "5"], true).unwrap();
        assert_eq!(launch.quit_after, Some(Duration::from_secs(5)));
    }

    #[test]
    fn quit_after_needs_a_number() {
        assert_eq!(
            parse(&["--quit-after"], true),
            Err(LaunchError::MissingSeconds)
        );
        assert_eq!(
            parse(&["--quit-after", "soon"], true),
            Err(LaunchError::BadSeconds("soon".to_string()))
        );
    }

    #[test]
    fn quit_after_is_refused_in_a_release_build() {
        assert_eq!(
            parse(&["--quit-after", "5"], false),
            Err(LaunchError::DevBuildOnly("--quit-after"))
        );
    }

    #[test]
    fn background_works_only_in_a_dev_build() {
        assert!(parse(&["--background"], true).unwrap().background);
        assert_eq!(
            parse(&["--background"], false),
            Err(LaunchError::DevBuildOnly("--background"))
        );
    }

    #[test]
    fn the_parts_sheet_works_only_in_a_dev_build() {
        assert!(parse(&["--parts-sheet"], true).unwrap().parts_sheet);
        assert_eq!(
            parse(&["--parts-sheet"], false),
            Err(LaunchError::DevBuildOnly("--parts-sheet"))
        );
    }

    #[test]
    fn measure_start_works_in_a_release_build() {
        let launch = parse(&["--measure-start"], false).unwrap();
        assert_eq!(launch.measure_start, Some(StartMeasure::NoDraw));
        let launch = parse(&["--measure-start-window"], false).unwrap();
        assert_eq!(launch.measure_start, Some(StartMeasure::Window));
    }

    #[test]
    fn measure_typing_needs_a_file_and_works_in_a_release_build() {
        let launch = parse(&["--measure-typing", "/work/main.rs"], false).unwrap();
        assert_eq!(launch.measure_typing, Some(PathBuf::from("/work/main.rs")));
        assert_eq!(
            parse(&["--measure-typing"], false),
            Err(LaunchError::MissingFile)
        );
    }

    #[test]
    fn measure_terminal_works_in_a_release_build() {
        let launch = parse(&["--measure-terminal"], false).unwrap();
        assert!(launch.measure_terminal);
    }

    #[test]
    fn other_arguments_are_ignored() {
        assert_eq!(
            parse(&["-NSDocumentRevisionsDebugMode"], false),
            Ok(Launch::default())
        );
    }
}
