pub mod cargo;
mod flags;
pub mod project;
pub mod toolchain;
mod variables;

use std::path::{Path, PathBuf};

const RUN_THEIR_ARGUMENTS: [&str; 20] = [
    "bash",
    "bun",
    "cargo",
    "dash",
    "deno",
    "env",
    "fish",
    "just",
    "ksh",
    "make",
    "nice",
    "node",
    "nohup",
    "npx",
    "osascript",
    "perl",
    "python",
    "ruby",
    "sh",
    "zsh",
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Named {
    Program(PathBuf),
    MaybeProgram(PathBuf),
    Unclear(String),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Unreadable;

fn relative_to(base: &Path, value: &str) -> Option<Named> {
    value
        .contains('/')
        .then(|| Named::Program(base.join(value)))
}

fn relative_to_an_unknown_folder(value: &str) -> Option<Named> {
    value.contains('/').then(|| absolute(value))
}

fn absolute(value: &str) -> Named {
    if Path::new(value).is_absolute() {
        Named::Program(PathBuf::from(value))
    } else {
        Named::Unclear(value.to_string())
    }
}

fn if_it_looks_like_a_path(value: &str) -> Option<Named> {
    value.contains(['/', '.']).then(|| absolute(value))
}

fn if_its_a_program(base: &Path, value: &str) -> Vec<Named> {
    let first_word = value.split_whitespace().next().unwrap_or_default();
    [value, first_word]
        .into_iter()
        .filter(|path| path.contains('/'))
        .map(|path| Named::MaybeProgram(base.join(path)))
        .collect()
}

fn command(words: &[String], program: impl Fn(&str) -> Option<Named>) -> Vec<Named> {
    let Some((first, arguments)) = words.split_first() else {
        return Vec::new();
    };
    if !arguments.is_empty() && runs_its_arguments(first) {
        return vec![Named::Unclear(words.join(" "))];
    }
    let in_arguments = arguments
        .iter()
        .filter_map(|argument| if_it_looks_like_a_path(option_value(argument)));
    program(first).into_iter().chain(in_arguments).collect()
}

fn runs_its_arguments(program: &str) -> bool {
    let name = program.rsplit('/').next().unwrap_or_default();
    let without_version =
        name.trim_end_matches(|letter: char| letter.is_ascii_digit() || letter == '.');
    RUN_THEIR_ARGUMENTS.contains(&without_version)
}

fn option_value(argument: &str) -> &str {
    match argument.split_once('=') {
        Some((name, value)) if name.starts_with('-') => value,
        _ => argument,
    }
}

fn split_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(text: &str) -> Vec<Named> {
        let base = Path::new("/repos/api");
        command(&split_words(text), |program| relative_to(base, program))
    }

    fn program(path: &str) -> Named {
        Named::Program(PathBuf::from(path))
    }

    #[test]
    fn a_program_with_a_slash_is_a_path_and_one_without_comes_from_your_path() {
        assert_eq!(named("tools/run"), [program("/repos/api/tools/run")]);
        assert_eq!(named("/opt/run --fast"), [program("/opt/run")]);
        assert_eq!(named("sccache"), []);
        assert_eq!(named(""), []);
    }

    #[test]
    fn an_argument_that_looks_like_a_path_counts() {
        assert_eq!(named("probe-rs run --chip STM32F4"), []);
        assert_eq!(named("gdb -x /opt/a.gdb"), [program("/opt/a.gdb")]);
        assert_eq!(named("gdb --command=/opt/a.gdb"), [program("/opt/a.gdb")]);
        for (text, path) in [
            ("gdb -x tools/a", "tools/a"),
            ("gdb -x a.gdb", "a.gdb"),
            ("gdb --command=a.gdb", "a.gdb"),
        ] {
            assert_eq!(named(text), [Named::Unclear(path.to_string())], "{text}");
        }
    }

    #[test]
    fn a_program_that_runs_its_arguments_is_unclear() {
        for text in [
            "sh run",
            "/bin/bash -c run",
            "python3.12 run",
            "cargo xtask",
        ] {
            assert_eq!(named(text), [Named::Unclear(text.to_string())], "{text}");
        }
        assert_eq!(named("sh"), []);
    }
}
