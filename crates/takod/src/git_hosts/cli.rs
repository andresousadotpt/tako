use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;

use super::response::{self, Response};
use super::text::HostText;
use crate::git::ignore_inherited_repo;
use crate::git::process::{RunError, run_within};

const CALL_LIMIT: Duration = Duration::from_secs(30);
const NO_REPO: &str = "/";
const OUTPUT_VARIABLES: [&str; 6] = [
    "CLICOLOR_FORCE",
    "DEBUG",
    "GH_DEBUG",
    "GH_FORCE_TTY",
    "GLAB_DEBUG",
    "GLAB_DEBUG_HTTP",
];
const NOT_MODIFIED: u16 = 304;
const NOT_FOUND: &str = "(HTTP 404)";

pub struct CliSetup {
    program: PathBuf,
    search_path: Option<OsString>,
    known_values: Arc<[String]>,
}

impl CliSetup {
    pub fn new(program: PathBuf) -> CliSetup {
        CliSetup {
            program,
            search_path: None,
            known_values: Arc::default(),
        }
    }

    pub fn with_search_path(mut self, path: OsString) -> CliSetup {
        self.search_path = (!path.is_empty()).then_some(path);
        self
    }

    pub fn with_known_values(mut self, values: Arc<[String]>) -> CliSetup {
        self.known_values = values;
        self
    }
}

pub struct HostCli {
    name: &'static str,
    env: &'static [(&'static str, &'static str)],
    setup: CliSetup,
    limit: Duration,
}

#[derive(Debug)]
pub enum HostError {
    Io {
        command: String,
        error: io::Error,
    },
    Failed {
        command: String,
        exit: Option<i32>,
        output: String,
    },
    TooSlow {
        command: String,
        limit: Duration,
    },
    Unreadable {
        command: String,
    },
}

pub struct Printed {
    pub is_success: bool,
    pub exit: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

pub enum Fetched<T> {
    NotModified,
    Body { value: T, etag: Option<String> },
}

impl HostCli {
    pub fn new(
        name: &'static str,
        env: &'static [(&'static str, &'static str)],
        setup: CliSetup,
    ) -> HostCli {
        HostCli {
            name,
            env,
            setup,
            limit: CALL_LIMIT,
        }
    }

    pub fn run(&self, args: &[&str], input: Option<&str>) -> Result<Printed, HostError> {
        let input = input.map(|text| text.as_bytes().to_vec());
        let finished =
            run_within(&mut self.command(args), input, self.limit).map_err(
                |error| match error {
                    RunError::Io(error) => HostError::Io {
                        command: self.shown_command(args),
                        error,
                    },
                    RunError::TooSlow => HostError::TooSlow {
                        command: self.shown_command(args),
                        limit: self.limit,
                    },
                },
            )?;
        Ok(Printed {
            is_success: finished.status.success(),
            exit: finished.status.code(),
            stdout: String::from_utf8_lossy(&finished.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&finished.stderr).into_owned(),
        })
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(&self.setup.program);
        ignore_inherited_repo(&mut command);
        for name in OUTPUT_VARIABLES {
            command.env_remove(name);
        }
        command
            .args(args)
            .current_dir(NO_REPO)
            .env("NO_COLOR", "1")
            .envs(self.env.iter().copied());
        if let Some(path) = &self.setup.search_path {
            command.env("PATH", path);
        }
        command
    }

    pub fn succeed(&self, args: &[&str], input: Option<&str>) -> Result<String, HostError> {
        let printed = self.run(args, input)?;
        if printed.is_success {
            Ok(printed.stdout)
        } else {
            Err(self.failed(args, &printed))
        }
    }

    pub fn json<T: DeserializeOwned>(&self, args: &[&str]) -> Result<T, HostError> {
        let printed = self.succeed(args, None)?;
        self.parse(args, &printed)
    }

    pub fn pages<T: DeserializeOwned>(&self, args: &[&str]) -> Result<Vec<T>, HostError> {
        let printed = self.succeed(args, None)?;
        serde_json::Deserializer::from_str(&printed)
            .into_iter::<Vec<T>>()
            .collect::<Result<Vec<Vec<T>>, _>>()
            .map(|pages| pages.into_iter().flatten().collect())
            .map_err(|error| self.unreadable(args, &error))
    }

    pub fn fetch<T: DeserializeOwned>(&self, args: &[&str]) -> Result<Fetched<T>, HostError> {
        let printed = self.run(args, None)?;
        match response::parse(&printed.stdout) {
            Some(Response { status, .. }) if status == NOT_MODIFIED => Ok(Fetched::NotModified),
            Some(Response { body, etag, .. }) if printed.is_success => Ok(Fetched::Body {
                value: self.parse(args, body)?,
                etag: etag.map(str::to_string),
            }),
            _ => Err(self.failed(args, &printed)),
        }
    }

    pub fn parse<T: DeserializeOwned>(&self, args: &[&str], json: &str) -> Result<T, HostError> {
        serde_json::from_str(json).map_err(|error| self.unreadable(args, &error))
    }

    fn unreadable(&self, args: &[&str], error: &serde_json::Error) -> HostError {
        let command = self.shown_command(args);
        tracing::warn!(
            command,
            line = error.line(),
            column = error.column(),
            kind = ?error.classify(),
            "can't read what a git host CLI printed"
        );
        HostError::Unreadable { command }
    }

    pub fn unexpected(&self, args: &[&str]) -> HostError {
        HostError::Unreadable {
            command: self.shown_command(args),
        }
    }

    pub fn failed(&self, args: &[&str], printed: &Printed) -> HostError {
        let output = [&printed.stderr, &printed.stdout]
            .into_iter()
            .map(|text| text.trim())
            .find(|text| !text.is_empty())
            .unwrap_or_default();
        self.failed_with(args, printed.exit, output)
    }

    pub fn failed_with(&self, args: &[&str], exit: Option<i32>, output: &str) -> HostError {
        HostError::Failed {
            command: self.shown_command(args),
            exit,
            output: self.redact(output),
        }
    }

    fn shown_command(&self, args: &[&str]) -> String {
        self.redact(&format!("{} {}", self.name, args.join(" ")))
    }

    pub fn redact(&self, text: &str) -> String {
        tako_redact::redact(text, &self.setup.known_values)
    }

    pub fn text(&self, exact: &str) -> HostText {
        HostText::new(exact, &self.setup.known_values)
    }
}

impl HostError {
    pub fn is_not_found(&self) -> bool {
        matches!(self, HostError::Failed { output, .. } if output.contains(NOT_FOUND))
    }
}

impl fmt::Display for HostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HostError::Io { command, error } => write!(formatter, "can't run {command}: {error}"),
            HostError::Failed { output, .. } => formatter.write_str(output),
            HostError::TooSlow { command, limit } => write!(
                formatter,
                "{command} took over {} seconds, so tako stopped it",
                limit.as_secs()
            ),
            HostError::Unreadable { command } => {
                write!(formatter, "{command} printed something tako can't read")
            }
        }
    }
}

impl std::error::Error for HostError {}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tako_testkit::sample;

    use super::*;

    fn shell(known_values: &[&str]) -> HostCli {
        let values: Vec<String> = known_values.iter().map(|value| value.to_string()).collect();
        let setup = CliSetup::new("/bin/sh".into())
            .with_search_path("/usr/bin:/bin".into())
            .with_known_values(values.into());
        HostCli::new("sh", &[("GH_PROMPT_DISABLED", "1")], setup)
    }

    #[test]
    fn a_failure_hides_every_secret_in_the_output_and_the_command() {
        let token = sample::github_token();
        let script = format!("echo 'bad token {token} for blue-door' >&2; exit 4");
        let error = shell(&["blue-door"])
            .succeed(&["-c", &script], None)
            .unwrap_err();
        let HostError::Failed {
            command,
            exit,
            output,
        } = &error
        else {
            panic!("{error:?}");
        };
        assert_eq!(*exit, Some(4));
        assert_eq!(output, "bad token [REDACTED] for [REDACTED]");
        for shown in [command, &error.to_string(), &format!("{error:?}")] {
            assert!(!shown.contains(&token) && !shown.contains("blue-door"));
        }
    }

    #[test]
    fn a_failure_with_no_error_output_shows_what_it_printed() {
        let error = shell(&[]).succeed(&["-c", "echo sorry; exit 1"], None);
        assert_eq!(error.unwrap_err().to_string(), "sorry");
    }

    #[test]
    fn output_that_isnt_json_never_shows_in_the_error() {
        let error = shell(&[])
            .json::<Vec<u8>>(&["-c", "printf '\"blue\"'"])
            .unwrap_err();
        assert!(matches!(error, HostError::Unreadable { .. }));
        assert!(!error.to_string().contains("expected"));
    }

    #[test]
    fn a_call_stops_at_its_limit() {
        let cli = HostCli {
            limit: Duration::from_millis(100),
            ..shell(&[])
        };
        let error = cli.succeed(&["-c", "sleep 30"], None).unwrap_err();
        assert!(matches!(error, HostError::TooSlow { .. }));
    }

    #[test]
    fn a_call_runs_outside_any_repo_with_its_own_settings() {
        let printed = shell(&[])
            .succeed(
                &["-c", "echo \"$PWD $PATH $NO_COLOR $GH_PROMPT_DISABLED\""],
                None,
            )
            .unwrap();
        assert_eq!(printed.trim(), "/ /usr/bin:/bin 1 1");
    }

    #[test]
    fn a_call_drops_an_inherited_repo_and_debug_output() {
        let cli = shell(&[]);
        let command = cli.command(&[]);
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GH_DEBUG", "GLAB_DEBUG_HTTP"] {
            let is_dropped = command
                .get_envs()
                .any(|(variable, value)| variable == name && value.is_none());
            assert!(is_dropped, "{name} reaches the CLI");
        }
    }

    #[test]
    fn a_missing_program_is_an_error() {
        let setup = CliSetup::new(Path::new("/no/such/gh").to_path_buf());
        let error = HostCli::new("gh", &[], setup)
            .succeed(&["pr"], None)
            .unwrap_err();
        assert!(error.to_string().starts_with("can't run gh pr: "));
    }

    #[test]
    fn pages_join_into_one_list() {
        let pages: Vec<u8> = shell(&[])
            .pages(&["-c", "echo '[1,2][3]'; echo '[]'"])
            .unwrap();
        assert_eq!(pages, [1, 2, 3]);
    }
}
