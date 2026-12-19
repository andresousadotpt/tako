use std::fmt::Debug;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::env::AgentEnv;
use super::run::{RunError, run_within};

pub const CURL: &str = "curl";
pub const NPM: &str = "npm";
pub const DOWNLOAD_LIMIT: Duration = Duration::from_secs(300);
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
const OUTPUT_TAIL_LINES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockState {
    Pinned,
    MakeOne,
}

pub trait Installer: Debug + Send + Sync {
    fn download(&self, url: &str, to: &Path, env: &AgentEnv) -> Result<(), String>;
    fn install(&self, folder: &Path, lock: LockState, env: &AgentEnv) -> Result<(), String>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NpmInstaller;

impl Installer for NpmInstaller {
    fn download(&self, url: &str, to: &Path, env: &AgentEnv) -> Result<(), String> {
        let mut curl = command(CURL, env)?;
        curl.args(["--fail", "--silent", "--show-error", "--location"])
            .args(["--proto", "=https", "--output"])
            .arg(to)
            .arg(url);
        run_quietly(&mut curl, DOWNLOAD_LIMIT)
    }

    fn install(&self, folder: &Path, lock: LockState, env: &AgentEnv) -> Result<(), String> {
        let mut npm = command(NPM, env)?;
        npm.current_dir(folder).args(match lock {
            LockState::Pinned => NPM_CI,
            LockState::MakeOne => NPM_INSTALL,
        });
        run_quietly(&mut npm, INSTALL_LIMIT)
    }
}

fn command(program: &str, env: &AgentEnv) -> Result<Command, String> {
    let found = env
        .find(Path::new(program))
        .ok_or_else(|| format!("{program} isn't on your PATH."))?;
    let mut command = Command::new(found);
    command.env("PATH", &env.path);
    Ok(command)
}

fn run_quietly(command: &mut Command, limit: Duration) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    match run_within(command, limit) {
        Ok(finished) if finished.status.success() => Ok(()),
        Ok(finished) => Err(format!(
            "{} failed: {}",
            short_name(&program),
            tail(&finished.stderr)
        )),
        Err(RunError::Start(error)) => Err(format!("Can't run {program}: {error}.")),
        Err(RunError::TooSlow(limit)) => Err(format!(
            "{} still ran after {} seconds, so tako stopped it.",
            short_name(&program),
            limit.as_secs()
        )),
    }
}

fn short_name(program: &str) -> String {
    Path::new(program).file_name().map_or_else(
        || program.to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn tail(output: &str) -> String {
    let lines: Vec<&str> = output.trim().lines().collect();
    let start = lines.len().saturating_sub(OUTPUT_TAIL_LINES);
    lines[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_lines_of_the_output() {
        let output: String = (1..=30).map(|line| format!("line {line}\n")).collect();
        let kept = tail(&output);
        assert!(kept.starts_with("line 11\n"));
        assert!(kept.ends_with("line 30"));
    }

    #[test]
    fn a_missing_program_says_so() {
        let error = NpmInstaller
            .install(Path::new("/"), LockState::Pinned, &AgentEnv::default())
            .unwrap_err();
        assert_eq!(error, "npm isn't on your PATH.");
    }
}
