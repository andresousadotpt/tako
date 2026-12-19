use std::fmt;
use std::time::Duration;

const QUIT_AFTER: &str = "--quit-after";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Launch {
    pub quit_after: Option<Duration>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LaunchError {
    MissingSeconds,
    BadSeconds(String),
    DevBuildOnly,
}

impl fmt::Display for LaunchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchError::MissingSeconds => {
                write!(formatter, "{QUIT_AFTER} needs a number of seconds")
            }
            LaunchError::BadSeconds(value) => {
                write!(formatter, "{QUIT_AFTER} needs whole seconds, not {value}")
            }
            LaunchError::DevBuildOnly => {
                write!(formatter, "{QUIT_AFTER} works only in a dev build")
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
            if arg == QUIT_AFTER {
                launch.quit_after = Some(read_seconds(args.next(), dev_build)?);
            }
        }
        Ok(launch)
    }
}

fn read_seconds(value: Option<String>, dev_build: bool) -> Result<Duration, LaunchError> {
    if !dev_build {
        return Err(LaunchError::DevBuildOnly);
    }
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
            Err(LaunchError::DevBuildOnly)
        );
    }

    #[test]
    fn other_arguments_are_ignored() {
        assert_eq!(
            parse(&["-NSDocumentRevisionsDebugMode"], false),
            Ok(Launch::default())
        );
    }
}
