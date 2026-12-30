use std::fmt::Debug;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::adapter::Contents;
use super::env::AgentEnv;
use super::run::{Finished, RunError, StopSwitch, run_until_stopped};

pub const CURL: &str = "curl";
pub const NPM: &str = "npm";
pub const DOWNLOAD_LIMIT: Duration = Duration::from_secs(30 * 60);
pub const READ_LIMIT: Duration = Duration::from_secs(15);
pub const INSTALL_LIMIT: Duration = Duration::from_secs(600);
pub const NPM_CI: [&str; 5] = [
    "ci",
    "--ignore-scripts",
    "--omit=dev",
    "--no-audit",
    "--no-fund",
];
pub const NPM_INSTALL: [&str; 5] = [
    "install",
    "--ignore-scripts",
    "--omit=dev",
    "--no-audit",
    "--no-fund",
];
pub const NPM_LOCK_ONLY: [&str; 7] = [
    "--package-lock-only",
    "--allow-git=none",
    "--allow-remote=none",
    "--allow-file=none",
    "--allow-directory=none",
    "--registry=https://registry.npmjs.org/",
    "--no-progress",
];
const LARGEST_READ: &str = "8000000";
const GIVES_UP_ON_A_CONNECTION: [&str; 2] = ["--connect-timeout", "10"];
const GIVES_UP_ON_A_STALL: [&str; 4] = ["--speed-limit", "1000", "--speed-time", "30"];
const CONTENT_LENGTH: &str = "content-length";
pub const WITHOUT_THE_AGENT: &str = "--omit=optional";
const OUTPUT_TAIL_LINES: usize = 20;

pub const NO_SPACE_LEFT: &str = "No space left on this Mac.";
pub const NOT_WHAT_ITS_MAKER_PUBLISHED: &str =
    "The download isn't what its maker published. tako deleted it.";
const BAD_CHECKSUM: [&str; 1] = ["eintegrity"];
const NO_SPACE: [&str; 2] = ["enospc", "no space left"];
const NO_ANSWER: [&str; 11] = [
    "enotfound",
    "etimedout",
    "econnreset",
    "econnrefused",
    "eai_again",
    "enetunreach",
    "socket hang up",
    "could not resolve host",
    "failed to connect",
    "timed out",
    "too slow",
];
pub const STOPPED: &str = "The install was stopped.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockState {
    Pinned,
    MakeOne,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallError {
    pub problem: String,
    pub output: String,
}

impl InstallError {
    pub fn shown(&self, known_values: &[String]) -> String {
        let problem = tako_redact::redact(&self.problem, known_values);
        let output = tako_redact::redact_last_lines(&self.output, OUTPUT_TAIL_LINES, known_values);
        match output.trim() {
            "" => problem,
            output => format!("{problem} {output}"),
        }
    }

    pub fn reason(&self, source: &str) -> String {
        let says = |words: &[&str]| {
            let output = self.output.to_lowercase();
            words.iter().any(|word| output.contains(word))
        };
        if says(&NO_SPACE) {
            NO_SPACE_LEFT.to_string()
        } else if says(&BAD_CHECKSUM) {
            NOT_WHAT_ITS_MAKER_PUBLISHED.to_string()
        } else if says(&NO_ANSWER) {
            no_answer_from(source)
        } else if self.output.trim().is_empty() {
            self.problem.clone()
        } else {
            format!("{source} stopped with an error.")
        }
    }
}

fn no_answer_from(source: &str) -> String {
    format!("{source} gave no answer. Check your network.")
}

impl From<String> for InstallError {
    fn from(problem: String) -> InstallError {
        InstallError {
            problem,
            output: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Job {
    pub env: AgentEnv,
    pub switch: StopSwitch,
}

impl Job {
    pub fn with(env: AgentEnv) -> Job {
        Job {
            env,
            switch: StopSwitch::default(),
        }
    }
}

pub trait Installer: Debug + Send + Sync {
    fn read(&self, url: &str, job: &Job) -> Result<String, InstallError>;
    fn size(&self, url: &str, job: &Job) -> Option<u64>;
    fn download(&self, url: &str, to: &Path, job: &Job) -> Result<(), InstallError>;
    fn make_lock(&self, folder: &Path, job: &Job) -> Result<(), InstallError>;
    fn install(
        &self,
        folder: &Path,
        lock: LockState,
        contents: Contents,
        job: &Job,
    ) -> Result<(), InstallError>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NpmInstaller;

impl Installer for NpmInstaller {
    fn read(&self, url: &str, job: &Job) -> Result<String, InstallError> {
        let mut curl = curl(job)?;
        curl.args(["--max-filesize", LARGEST_READ]).arg(url);
        run(&mut curl, READ_LIMIT, job).map(|finished| finished.stdout)
    }

    fn size(&self, url: &str, job: &Job) -> Option<u64> {
        let mut curl = curl(job).ok()?;
        curl.arg("--head").arg(url);
        let headers = run(&mut curl, READ_LIMIT, job).ok()?.stdout;
        last_content_length(&headers)
    }

    fn download(&self, url: &str, to: &Path, job: &Job) -> Result<(), InstallError> {
        let mut curl = curl(job)?;
        curl.args(GIVES_UP_ON_A_STALL)
            .arg("--output")
            .arg(to)
            .arg(url);
        run(&mut curl, DOWNLOAD_LIMIT, job).map(|_| ())
    }

    fn make_lock(&self, folder: &Path, job: &Job) -> Result<(), InstallError> {
        let mut npm = command(NPM, &job.env)?;
        npm.current_dir(folder)
            .args(NPM_INSTALL)
            .args(NPM_LOCK_ONLY);
        run(&mut npm, INSTALL_LIMIT, job).map(|_| ())
    }

    fn install(
        &self,
        folder: &Path,
        lock: LockState,
        contents: Contents,
        job: &Job,
    ) -> Result<(), InstallError> {
        let mut npm = command(NPM, &job.env)?;
        npm.current_dir(folder).args(match lock {
            LockState::Pinned => NPM_CI,
            LockState::MakeOne => NPM_INSTALL,
        });
        if contents == Contents::AdapterAlone {
            npm.arg(WITHOUT_THE_AGENT);
        }
        run(&mut npm, INSTALL_LIMIT, job).map(|_| ())
    }
}

fn curl(job: &Job) -> Result<Command, String> {
    let mut curl = command(CURL, &job.env)?;
    curl.args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--proto", "=https"])
        .args(GIVES_UP_ON_A_CONNECTION);
    Ok(curl)
}

fn last_content_length(headers: &str) -> Option<u64> {
    headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.trim().eq_ignore_ascii_case(CONTENT_LENGTH))
        .filter_map(|(_, value)| value.trim().parse().ok())
        .next_back()
        .filter(|bytes| *bytes > 0)
}

fn command(program: &str, env: &AgentEnv) -> Result<Command, String> {
    let found = env
        .find(Path::new(program))
        .ok_or_else(|| format!("{program} isn't on your PATH."))?;
    let mut command = Command::new(found);
    command.env("PATH", &env.path);
    Ok(command)
}

fn run(command: &mut Command, limit: Duration, job: &Job) -> Result<Finished, InstallError> {
    let program = command.get_program().to_string_lossy().into_owned();
    match run_until_stopped(command, limit, &job.switch) {
        Ok(finished) if finished.status.success() => Ok(finished),
        Ok(finished) => Err(InstallError {
            problem: format!("{} failed:", short_name(&program)),
            output: finished.stderr,
        }),
        Err(RunError::Start(error)) => Err(format!("Can't run {program}: {error}.").into()),
        Err(RunError::Stopped) => Err(STOPPED.to_string().into()),
        Err(RunError::TooSlow(limit)) => Err(format!(
            "{} still ran after {} seconds, so tako stopped it.",
            short_name(&program),
            limit.as_secs()
        )
        .into()),
    }
}

fn short_name(program: &str) -> String {
    Path::new(program).file_name().map_or_else(
        || program.to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_lines_of_the_output() {
        let error = InstallError {
            problem: "npm failed:".to_string(),
            output: (1..=30).map(|line| format!("line {line}\n")).collect(),
        };
        let shown = error.shown(&[]);
        assert!(shown.starts_with("npm failed: line 11\n"));
        assert!(shown.ends_with("line 30"));
    }

    #[test]
    fn says_in_one_line_why_an_install_failed() {
        let failed = |output: &str| {
            let error = InstallError {
                problem: "npm failed:".to_string(),
                output: output.to_string(),
            };
            error.reason("npm")
        };
        assert_eq!(
            failed("npm error code ENOTFOUND"),
            "npm gave no answer. Check your network."
        );
        assert_eq!(
            failed("curl: (6) Could not resolve host: registry.npmjs.org"),
            "npm gave no answer. Check your network."
        );
        assert_eq!(failed("npm error code ENOSPC"), NO_SPACE_LEFT);
        assert_eq!(
            failed("npm error code EINTEGRITY"),
            NOT_WHAT_ITS_MAKER_PUBLISHED
        );
        assert_eq!(failed("npm error code E500"), "npm stopped with an error.");
        assert_eq!(
            InstallError::from("npm isn't on your PATH.".to_string()).reason("npm"),
            "npm isn't on your PATH."
        );
    }

    #[test]
    fn names_the_host_that_gave_no_answer() {
        let error = InstallError {
            problem: "curl failed:".to_string(),
            output: "curl: (28) Operation too slow.".to_string(),
        };
        assert_eq!(
            error.reason("github.com"),
            "github.com gave no answer. Check your network."
        );
    }

    #[test]
    fn a_size_comes_from_the_last_answer() {
        let headers =
            "HTTP/2 302\r\ncontent-length: 0\r\n\r\nHTTP/2 200\r\nContent-Length: 4096\r\n";
        assert_eq!(last_content_length(headers), Some(4096));
        assert_eq!(last_content_length("HTTP/2 200\r\n"), None);
    }

    #[test]
    fn a_missing_program_says_so() {
        let error = NpmInstaller
            .install(
                Path::new("/"),
                LockState::Pinned,
                Contents::WithAgent,
                &Job::default(),
            )
            .unwrap_err();
        assert_eq!(error.shown(&[]), "npm isn't on your PATH.");
    }
}
