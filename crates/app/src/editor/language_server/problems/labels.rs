use std::path::Path;

use tako_protocol::language_server::{Language, Problem};

use crate::editor::language_server::labels::grouped;

pub const QUICK_FIXES: &str = "Quick fixes";
pub const PROBLEMS: &str = "Problems";
pub const SHOW_WHEN_DONE: &str = "Problems show here when it's done.";
pub const COME_FROM_THE_SERVER: &str = "Problems come from the language server.";

pub fn count_in(problems: usize, whole_repo: bool) -> String {
    format!("{} in {}", grouped(problems), files(whole_repo))
}

pub fn none_in(whole_repo: bool) -> String {
    format!("No problems in {}", files(whole_repo))
}

fn files(whole_repo: bool) -> &'static str {
    if whole_repo { "the repo" } else { "open files" }
}

pub fn which_of(number: usize, all: usize) -> String {
    format!("Problem {} of {}", grouped(number + 1), grouped(all))
}

pub fn what_it_checks(language: Language, repo_code: bool) -> &'static str {
    match (language, repo_code) {
        (Language::Typescript, _) => "TypeScript checks only the files you have open.",
        (Language::Rust, false) => {
            "cargo check is off for this repo, so most Rust errors don't show."
        }
        (Language::Rust, true) => "cargo check runs on each save.",
    }
}

pub fn code_of(file: &Path, problem: &Problem) -> Option<String> {
    let code = problem.code.as_deref()?;
    Some(match Language::of(file) {
        Some(Language::Typescript) => format!("ts({code})"),
        Some(Language::Rust) | None => code.to_string(),
    })
}

pub fn first_line(message: &str) -> &str {
    message.lines().next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use tako_protocol::language_server::{Severity, TextPlace};

    use super::*;

    #[test]
    fn a_code_from_typescript_names_its_source() {
        let code = |file: &str, code: Option<&str>| {
            let problem = Problem {
                start: TextPlace::default(),
                end: TextPlace::default(),
                severity: Severity::Error,
                message: String::new(),
                code: code.map(str::to_string),
            };
            code_of(Path::new(file), &problem)
        };
        assert_eq!(code("a.ts", Some("2339")).as_deref(), Some("ts(2339)"));
        assert_eq!(code("a.rs", Some("E0382")).as_deref(), Some("E0382"));
        assert_eq!(code("a.ts", None), None);
    }

    #[test]
    fn the_counts_say_where_and_which() {
        assert_eq!(count_in(1_204, false), "1,204 in open files");
        assert_eq!(count_in(4, true), "4 in the repo");
        assert_eq!(which_of(1, 1_204), "Problem 2 of 1,204");
    }
}
