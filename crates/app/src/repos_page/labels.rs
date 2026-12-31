use std::path::Path;

use tako_protocol::language_server::Language;
use tako_protocol::repo_settings::LearningDial;

use crate::editor::language_server::labels::{name, short_path};

pub const TITLE: &str = "Repos";
pub const WHAT_IT_IS: &str = "Settings here follow the repo into every session.";
pub const ANY: &str = "Any";
pub const LEARNING: &str = "Learning";
pub const DEFAULT_LOOP: &str = "Default loop";
pub const FOLDERS: &str = "Folders";
pub const LANGUAGE_SERVERS: &str = "Language servers";
pub const SHOW: &str = "Show";
pub const SAME_REMOTE: &str = "same remote, same repo";
pub const BUSINESS_KNOWLEDGE: &str = "Business knowledge";
pub const NEVER_COMMITTED: &str = "never committed";
pub const YOUR_DEFAULT: &str = "Your default";
pub const USE_MY_DEFAULT: &str = "Use my default";
pub const NO_RULES_YET: &str =
    "No rules yet. When you tell an arm a rule of your business, tako asks if it should keep it.";
pub const ALL_REPOS: &str = "All repos";
pub const NO_REPOS_YET: &str = "No repos yet";
pub const CHECK_THE_SPELLING: &str = "Check the spelling, or try fewer words.";
pub const CLEAR_SEARCH: &str = "Clear search";
pub const CLEAR_FILTER: &str = "Clear filter";
pub const TRY_AGAIN: &str = "Try again";
pub const CANT_LIST: &str = "tako can't list your repos";

pub const HOW_A_REPO_GETS_HERE: &str =
    "A repo shows up here the first time a session opens one of its folders.";

pub fn search(repos: usize) -> String {
    format!("Search {}", counted(repos, "repo"))
}

pub fn sort_by(sort: &str) -> String {
    format!("Sort: {sort}")
}

pub fn only_with_the_dial(dial: Option<LearningDial>) -> String {
    format!("Dial: {}", dial.map_or(ANY, self::dial))
}

pub fn dial(dial: LearningDial) -> &'static str {
    match dial {
        LearningDial::Learn => "Learn",
        LearningDial::Balanced => "Balanced",
        LearningDial::Ship => "Ship",
    }
}

pub fn what_the_dial_does(dial: LearningDial) -> &'static str {
    match dial {
        LearningDial::Learn => {
            "tako asks on every task, even a small one. The Writer can leave code for you to write."
        }
        LearningDial::Balanced => {
            "tako decides per task. Auth and payments always get one question before merge."
        }
        LearningDial::Ship => "tako asks no questions, and spends no tokens on learning.",
    }
}

pub fn yours_is(yours: &str) -> String {
    format!("Yours is {yours}.")
}

pub fn under_a_repo(address: &str, folders: usize) -> String {
    format!("{address} · {}", counted(folders, "folder"))
}

pub fn when_the_loop_runs(yours: &str) -> String {
    let yours = yours_is(yours);
    format!("Used here unless the task or the session picks another. {yours}")
}

pub fn under_the_list(shown: usize, total: usize, newest_first: bool) -> String {
    let order = if newest_first {
        ", most recent first"
    } else {
        ""
    };
    let total = counted(total, "repo");
    format!("{shown} of {total}{order}. {HOW_A_REPO_GETS_HERE}")
}

pub fn no_repo_matches(query: &str) -> String {
    format!("No repo matches “{query}”")
}

pub fn no_repo_with_the_dial(dial: LearningDial, query: &str) -> String {
    let dial = self::dial(dial);
    if query.is_empty() {
        format!("No {dial} repos")
    } else {
        format!("No {dial} repo matches “{query}”")
    }
}

pub fn without_the_filter(repos: usize) -> String {
    let ending = if repos == 1 { "es" } else { "" };
    format!(
        "{} match{ending} without the filter.",
        counted(repos, "repo")
    )
}

pub fn language(language: Language) -> &'static str {
    match language {
        Language::Rust => "Rust",
        Language::Typescript => "TypeScript",
    }
}

pub fn accepted_files(accepted: usize, files: usize) -> String {
    if accepted == files {
        format!("You accepted {}.", counted(files, "program file"))
    } else {
        format!(
            "You accepted {accepted} of {}.",
            counted(files, "program file")
        )
    }
}

pub fn off_until_it_runs_the_repos_code(
    language: Language,
    file: &Path,
    names_a_program: bool,
) -> String {
    let why = if names_a_program {
        "runs a program from this repo"
    } else {
        "can run this repo's own code"
    };
    format!(
        "{} is off, because {} {why}. To turn it on, let it run the repo's own code.",
        name(language),
        short_path(file)
    )
}

pub fn cant_read(file: &str) -> String {
    format!("tako can't read {file}")
}

pub fn why_and_where(why: &str, folder: &str) -> String {
    let why = why.trim_end_matches('.');
    format!("{why}. The file is in {folder}.")
}

pub fn why_the_rows_cant_change(why: &str) -> String {
    let why = why.trim_end_matches('.');
    format!("{why}. You can't change these until the file is fixed.")
}

fn counted(count: usize, name: &str) -> String {
    let ending = if count == 1 { "" } else { "s" };
    format!("{count} {name}{ending}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_repo_and_one_folder_have_no_s() {
        assert_eq!(search(1), "Search 1 repo");
        assert_eq!(search(128), "Search 128 repos");
        let line = under_a_repo("github.com/acme/web", 1);
        assert_eq!(line, "github.com/acme/web · 1 folder");
    }

    #[test]
    fn the_line_on_program_files_says_when_you_didnt_accept_each_one() {
        assert_eq!(accepted_files(1, 1), "You accepted 1 program file.");
        assert_eq!(accepted_files(2, 2), "You accepted 2 program files.");
        assert_eq!(accepted_files(1, 2), "You accepted 1 of 2 program files.");
    }

    #[test]
    fn a_filter_that_hides_every_repo_says_how_many_it_hides() {
        assert_eq!(without_the_filter(1), "1 repo matches without the filter.");
        assert_eq!(without_the_filter(3), "3 repos match without the filter.");
        let balanced = LearningDial::Balanced;
        assert_eq!(no_repo_with_the_dial(balanced, ""), "No Balanced repos");
        assert_eq!(
            no_repo_with_the_dial(balanced, "web"),
            "No Balanced repo matches “web”"
        );
    }

    #[test]
    fn a_reason_ends_with_one_full_stop() {
        let folder = "~/.tako/repos/api";
        let shown = "Permission denied. The file is in ~/.tako/repos/api.";
        assert_eq!(why_and_where("Permission denied", folder), shown);
        assert_eq!(why_and_where("Permission denied.", folder), shown);
    }

    #[test]
    fn the_line_under_the_list_says_the_order_only_when_its_by_day() {
        assert!(under_the_list(4, 128, true).starts_with("4 of 128 repos, most recent first. A "));
        assert!(under_the_list(1, 1, false).starts_with("1 of 1 repo. A repo shows up"));
    }
}
