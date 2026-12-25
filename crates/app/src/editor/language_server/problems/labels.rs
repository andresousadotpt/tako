use std::path::Path;

use tako_protocol::language_server::{Language, Problem};

use crate::editor::language_server::labels::grouped;
use tako_protocol::repo_or_folder::RepoOrFolder;

pub const QUICK_FIXES: &str = "Quick fixes";
pub const PROBLEMS: &str = "Problems";
pub const SHOW_WHEN_DONE: &str = "Problems show here when it's done.";
pub const COME_FROM_THE_SERVER: &str = "Problems come from the language server.";

pub fn count_in(problems: usize, all_of: Option<RepoOrFolder>) -> String {
    format!("{} in {}", grouped(problems), files(all_of))
}

pub fn none_in(all_of: Option<RepoOrFolder>) -> String {
    format!("No problems in {}", files(all_of))
}

fn files(all_of: Option<RepoOrFolder>) -> String {
    match all_of {
        Some(own) => format!("the {}", own.word()),
        None => "open files".to_string(),
    }
}

pub fn which_of(number: usize, all: usize) -> String {
    format!("Problem {} of {}", grouped(number + 1), grouped(all))
}

pub fn what_it_checks(language: Language, repo_code: bool, own: RepoOrFolder) -> String {
    match (language, repo_code) {
        (Language::Typescript, _) => "TypeScript checks only the files you have open.".to_string(),
        (Language::Rust, false) => format!(
            "cargo check is off for this {}, so most Rust errors don't show.",
            own.word()
        ),
        (Language::Rust, true) => "cargo check runs on each save.".to_string(),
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
        assert_eq!(count_in(1_204, None), "1,204 in open files");
        assert_eq!(count_in(4, Some(RepoOrFolder::Repo)), "4 in the repo");
        assert_eq!(count_in(4, Some(RepoOrFolder::Folder)), "4 in the folder");
        assert_eq!(which_of(1, 1_204), "Problem 2 of 1,204");
    }
}
