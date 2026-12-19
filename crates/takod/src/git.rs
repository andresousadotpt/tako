use std::fmt;
use std::io;
use std::path::Path;
use std::process::{Command, Output, Stdio};

pub struct Git<'a> {
    pub program: &'a Path,
    pub folder: &'a Path,
}

#[derive(Debug)]
pub enum GitError {
    Run(io::Error),
    Failed(String),
}

impl Git<'_> {
    pub fn run(&self, args: &[&str]) -> Result<String, GitError> {
        let output = self.output(args).map_err(GitError::Run)?;
        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(GitError::Failed(message));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub fn lines(&self, args: &[&str]) -> io::Result<Option<Vec<String>>> {
        match self.run(args) {
            Ok(text) => Ok(Some(non_empty_lines(&text))),
            Err(GitError::Failed(_)) => Ok(None),
            Err(GitError::Run(error)) => Err(error),
        }
    }

    fn output(&self, args: &[&str]) -> io::Result<Output> {
        Command::new(self.program)
            .arg("-C")
            .arg(self.folder)
            .args(["-c", "core.fsmonitor=false"])
            .args(args)
            .stdin(Stdio::null())
            .output()
    }
}

fn non_empty_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

impl fmt::Display for GitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitError::Run(error) => write!(formatter, "can't run git: {error}"),
            GitError::Failed(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for GitError {}
