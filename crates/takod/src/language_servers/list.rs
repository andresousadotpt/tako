use std::ffi::OsString;
use std::path::{Path, PathBuf};

use tako_protocol::language_server::Language;

use crate::agents::start::StartPlan;

const OLDEST_TYPESCRIPT: u32 = 7;
const VERSION_ARGS: [&str; 1] = ["--version"];

pub fn program(language: Language) -> &'static str {
    match language {
        Language::Rust => "rust-analyzer",
        Language::Typescript => "tsc",
    }
}

pub fn install(language: Language) -> &'static str {
    match language {
        Language::Rust => "rustup component add rust-analyzer",
        Language::Typescript => "npm install -g typescript",
    }
}

pub fn is_new_enough(language: Language, version: &str) -> bool {
    match language {
        Language::Rust => true,
        Language::Typescript => {
            major_version(version).is_some_and(|major| major >= OLDEST_TYPESCRIPT)
        }
    }
}

fn major_version(version: &str) -> Option<u32> {
    let number = version.split_whitespace().last()?;
    number.split('.').next()?.parse().ok()
}

pub fn version_plan(program: &Path, path: &OsString) -> StartPlan {
    plan(program, &VERSION_ARGS, path)
}

pub fn start_plan(language: Language, program: &Path, path: &OsString) -> StartPlan {
    let args: &[&str] = match language {
        Language::Rust => &[],
        Language::Typescript => &["--lsp", "--stdio"],
    };
    plan(program, args, path)
}

fn plan(program: &Path, args: &[&str], path: &OsString) -> StartPlan {
    StartPlan {
        program: PathBuf::from(program),
        args: args.iter().map(ToString::to_string).collect(),
        env: vec![("PATH".to_string(), path.clone())],
        meta: serde_json::Map::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typescript_needs_version_7_or_later() {
        let is_new_enough = |version| is_new_enough(Language::Typescript, version);
        assert!(is_new_enough("Version 7.1.2\n"));
        assert!(is_new_enough("Version 10.0.0-beta"));
        assert!(!is_new_enough("Version 6.0.3"));
        assert!(!is_new_enough(""));
        assert!(!is_new_enough("Version next"));
    }

    #[test]
    fn every_version_of_rust_analyzer_is_new_enough() {
        assert!(is_new_enough(Language::Rust, "rust-analyzer 0.3.3154"));
    }
}
