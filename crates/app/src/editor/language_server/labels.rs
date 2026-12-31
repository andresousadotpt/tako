use std::path::Path;

use gpui::SharedString;
use tako_protocol::language_server::{
    Language, LanguageServer, LanguageServerChoices, PlaceKind, RunIn,
};

use crate::labels::thousands;
use tako_protocol::repo_or_folder::RepoOrFolder;

pub const CHOOSE: &str = "Choose";
pub const CHANGE: &str = "Change";
pub const REVIEW: &str = "Review";
pub const COPY: &str = "Copy";
pub const TRY_AGAIN: &str = "Try again";
pub const SAVE: &str = "Save";
pub const READY: &str = "Language server ready";
pub const WAITING_FOR_TAKOD: &str = "Waiting for takod…";
pub const NO_SERVER_RUNS: &str = "No language server is running";
pub const NO_NAMES_FOUND: &str = "No names found";
pub const NO_FUNCTION_CALL_HERE: &str = "No function call here";
pub const NO_PARAMETERS: &str = "It has no parameters.";
pub const COMPLETION_KEYS: &str = "⌃Space";
pub const SIGNATURE_KEYS: &str = "⇧⌘Space";
pub const QUICK_FIXES_KEYS: &str = "⌘.";
pub const RENAME_KEYS: &str = "F2";
pub const WHERE_IT_RUNS: &str = "Where it runs";
pub const ACCEPT_AND_START: &str = "Accept and start";
pub const NOT_NOW: &str = "Not now";
pub const KEEP_IT_OFF: &str = "Keep it off";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Here {
    YourFolder,
    ArmsWorktree,
    ScratchFolder,
    ReposPage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    WhereItRuns,
    ItsOwnCode,
}

pub fn name(language: Language) -> &'static str {
    match language {
        Language::Rust => "rust-analyzer",
        Language::Typescript => "TypeScript",
    }
}

pub fn places_of(kind: PlaceKind) -> &'static str {
    match kind {
        PlaceKind::Definition => "Definitions of",
        PlaceKind::Declaration => "Declarations of",
        PlaceKind::TypeDefinition => "Type definitions of",
        PlaceKind::Implementation => "Implementations of",
        PlaceKind::Uses => "Uses of",
    }
}

fn places(kind: PlaceKind) -> &'static str {
    match kind {
        PlaceKind::Definition => "definitions",
        PlaceKind::Declaration => "declarations",
        PlaceKind::TypeDefinition => "type definitions",
        PlaceKind::Implementation => "implementations",
        PlaceKind::Uses => "uses",
    }
}

pub fn found_none(kind: PlaceKind) -> &'static str {
    match kind {
        PlaceKind::Definition => "No definition found",
        PlaceKind::Declaration => "No declaration found",
        PlaceKind::TypeDefinition => "No type definition found",
        PlaceKind::Implementation => "No implementations found",
        PlaceKind::Uses => "No uses found",
    }
}

pub fn nothing_uses(name: &str, own: RepoOrFolder) -> String {
    format!(
        "Nothing in this {} uses {name}. Text search (⇧⌘F) also looks in comments and in other kinds of files.",
        own.word()
    )
}

pub fn finding(kind: PlaceKind) -> String {
    format!("Finding {}…", places(kind))
}

pub fn cant_find(kind: PlaceKind) -> String {
    format!("tako can't find the {}", places(kind))
}

pub fn show_when_done(kind: PlaceKind) -> String {
    format!("The {} show here when it's done.", places(kind))
}

pub fn reads_the_code(language: Language, own: RepoOrFolder) -> String {
    format!("{} is reading the {}…", name(language), own.word())
}

pub fn looking_for(language: Language) -> String {
    format!("Looking for {}…", program_to_install(language))
}

pub fn cant_find_the_program(language: Language) -> String {
    format!(
        "tako can't find {}: it couldn't read your shell's PATH",
        program_to_install(language)
    )
}

pub fn program_to_install(language: Language) -> &'static str {
    match language {
        Language::Rust => "rust-analyzer",
        Language::Typescript => "TypeScript 7",
    }
}

pub fn why_it_isnt_ready(server: &LanguageServer, own: RepoOrFolder) -> String {
    if server.is_being_looked_for() {
        looking_for(server.language)
    } else {
        reads_the_code(server.language, own)
    }
}

pub fn press_again(keys: &str) -> String {
    format!("Press {keys} again when it's done.")
}

pub fn why_no_answer(language: Language, has_stopped: bool) -> String {
    let name = name(language);
    if has_stopped {
        format!("{name} stopped before it answered.")
    } else {
        format!("{name} didn't answer in time.")
    }
}

pub fn place_count(total: usize, shown: usize, files: usize) -> String {
    match (total > shown, files) {
        (true, _) => format!("{} of {}", grouped(shown), grouped(total)),
        (false, 1) => format!("{} in 1 file", grouped(shown)),
        (false, files) => format!("{} in {} files", grouped(shown), grouped(files)),
    }
}

pub fn used_in(places: usize) -> String {
    match places {
        1 => "used in 1 place".to_string(),
        places => format!("used in {} places", grouped(places)),
    }
}

pub fn grouped(count: usize) -> String {
    thousands(u32::try_from(count).unwrap_or(u32::MAX))
}

pub fn line_number(line: u32) -> SharedString {
    (line + 1).to_string().into()
}

pub fn problem_count(problems: usize) -> String {
    match problems {
        0 => "No problems".to_string(),
        1 => "1 problem".to_string(),
        problems => format!("{} problems", grouped(problems)),
    }
}

pub fn when_may_it_run(language: Language, repo: &str) -> String {
    format!("When may {} run in {repo}?", name(language))
}

pub fn what_it_is(language: Language, own: RepoOrFolder) -> [String; 2] {
    [
        format!(
            "{} is a program that gives you definitions, types, and problems. It runs in tako's sandbox.",
            name(language)
        ),
        format!(
            "The {}'s own code runs there too, but it can still read most of your files and use the network.",
            own.word()
        ),
    ]
}

pub fn start_in_scratch_folders(language: Language) -> String {
    format!("Start {} in scratch folders?", name(language))
}

pub fn what_your_answer_does_in_scratch_folders(language: Language) -> [&'static str; 3] {
    let never_runs = match language {
        Language::Rust => "Build scripts and proc macros never run there.",
        Language::Typescript => "Content mappers never run there.",
    };
    [
        "It gives you definitions, types, and problems. It runs in tako's sandbox.",
        "Your answer counts for every session with no folder.",
        never_runs,
    ]
}

pub fn run_its_own_code(own: RepoOrFolder) -> String {
    format!("Run the {}'s own code", own.word())
}

pub fn change_it_later(own: RepoOrFolder) -> &'static str {
    match own {
        RepoOrFolder::Repo => "You can change this later, here or in Repos.",
        RepoOrFolder::Folder => "You can change this later, here.",
    }
}

pub fn option_name(about: About, run_in: RunIn, own: RepoOrFolder) -> &'static str {
    match (about, run_in, own) {
        (About::WhereItRuns, RunIn::Off, _) => "Off",
        (About::ItsOwnCode, RunIn::Off, _) => "Never",
        (_, RunIn::YourFolder, RepoOrFolder::Repo) => "In your folder",
        (_, RunIn::YourFolder, RepoOrFolder::Folder) => "In this folder",
        (_, RunIn::Everywhere, _) => "In your folder and in worktrees",
    }
}

pub fn option_detail(about: About, run_in: RunIn, choices: &LanguageServerChoices) -> String {
    let own = RepoOrFolder::with(choices.has_repo);
    match about {
        About::WhereItRuns => where_it_runs(run_in, choices, own),
        About::ItsOwnCode => its_own_code(run_in, choices.language, own),
    }
}

fn where_it_runs(run_in: RunIn, choices: &LanguageServerChoices, own: RepoOrFolder) -> String {
    let which_programs = if choices.program_files.is_empty() {
        ""
    } else {
        " The program files below pick which rustc and cargo run."
    };
    match (run_in, own) {
        (RunIn::Off, _) => {
            "Nothing runs. You still get highlighting, folding, and search.".to_string()
        }
        (RunIn::YourFolder, RepoOrFolder::Repo) => {
            format!("It reads the repo's code and config.{which_programs}")
        }
        (RunIn::YourFolder, RepoOrFolder::Folder) => format!(
            "It reads the folder's code and config, also what an arm just wrote.{which_programs}"
        ),
        (RunIn::Everywhere, _) => "The same, also on code an arm just wrote.".to_string(),
    }
}

fn its_own_code(run_in: RunIn, language: Language, own: RepoOrFolder) -> String {
    let word = own.word();
    let detail = match (run_in, own, language) {
        (RunIn::Off, _, Language::Rust) => {
            return format!(
                "No build scripts, proc macros, cargo check, or programs from the {word}. The editor misses most Rust errors."
            );
        }
        (RunIn::Off, _, Language::Typescript) => "No content mappers.",
        (RunIn::YourFolder, RepoOrFolder::Repo, Language::Rust) => {
            "build.rs, proc macros, and programs from the repo on each load, and cargo check on save."
        }
        (RunIn::YourFolder, RepoOrFolder::Repo, Language::Typescript) => {
            "Content mappers on each load."
        }
        (RunIn::YourFolder, RepoOrFolder::Folder, Language::Rust) => {
            "build.rs, proc macros, programs from the folder, and cargo check. Also what an arm just wrote, without a permission prompt."
        }
        (RunIn::YourFolder, RepoOrFolder::Folder, Language::Typescript) => {
            "Content mappers. Also what an arm just wrote, without a permission prompt."
        }
        (RunIn::Everywhere, _, Language::Rust) => {
            "The same, on code an arm just wrote. An arm in Accept edits can write a build.rs, and it then runs without a permission prompt."
        }
        (RunIn::Everywhere, _, Language::Typescript) => {
            "The same, on code an arm just wrote. An arm in Accept edits can write a content mapper, and it then runs without a permission prompt."
        }
    };
    detail.to_string()
}

pub fn doesnt_run_in(language: Language, run_in: RunIn, own: RepoOrFolder) -> String {
    let place = match (run_in, own) {
        (RunIn::Off, _) => "here",
        (RunIn::YourFolder, RepoOrFolder::Repo) => "in your folder",
        (RunIn::YourFolder, RepoOrFolder::Folder) => "in this folder",
        (RunIn::Everywhere, _) => "in worktrees",
    };
    format!("{} doesn't run {place}.", name(language))
}

pub fn couldnt_save_your_choice(why: &str) -> String {
    format!("tako couldn't save your choice: {why}")
}

pub fn couldnt_save_your_answer(why: &str) -> String {
    format!("tako couldn't save your answer: {why}")
}

pub fn what_a_failed_save_keeps(language: Language, here: Here) -> String {
    const YOUR_ANSWERS: &str = "Your answers stay in this card.";
    match here {
        Here::ReposPage => YOUR_ANSWERS.to_string(),
        Here::YourFolder | Here::ArmsWorktree | Here::ScratchFolder => {
            format!("{} is still off here. {YOUR_ANSWERS}", name(language))
        }
    }
}

pub fn still_off_but_you_can_edit(language: Language) -> String {
    format!(
        "{} is still off here. You can still edit and save.",
        name(language)
    )
}

pub fn answers_not_saved_yet(language: Language, has_saved_choice: bool) -> String {
    if has_saved_choice {
        "These answers aren't saved yet. Your saved ones still count.".to_string()
    } else {
        format!(
            "These answers aren't saved yet. {} is still off here.",
            name(language)
        )
    }
}

pub fn program_files(files: usize, changed: usize, by: Option<&str>) -> String {
    match (files, changed, by) {
        (1, 0, _) => {
            "1 program file picks which programs run. Your answer accepts it as it is.".to_string()
        }
        (files, 0, _) => format!(
            "{files} program files pick which programs run. Your answer accepts them as they are."
        ),
        (1, _, Some(arm)) => {
            format!("{arm} changed the program file. Your answer accepts it as it is.")
        }
        (1, _, None) => "The program file changed. Your answer accepts it as it is.".to_string(),
        (files, changed, Some(arm)) => format!(
            "{arm} changed {changed} of {files} program files. Your answer accepts them as they are."
        ),
        (files, changed, None) => format!(
            "{changed} of {files} program files changed. Your answer accepts them as they are."
        ),
    }
}

pub fn runs_a_program(program: &str, own: RepoOrFolder) -> String {
    format!("Runs {program}, a program from this {}", own.word())
}

pub fn cant_tell_what_runs(setting: &str, own: RepoOrFolder) -> String {
    format!(
        "tako can't tell what {setting} runs, so it counts as this {}'s code",
        own.word()
    )
}

pub fn stays_off_with_never(file: &Path, own: RepoOrFolder) -> String {
    format!(
        "With Never, it stays off here, because {} runs a program from this {}.",
        short_path(file),
        own.word()
    )
}

pub fn can_run_code_with_never(file: &Path, own: RepoOrFolder) -> String {
    format!(
        "With Never, it stays off here, because {} can run this {}'s own code.",
        short_path(file),
        own.word()
    )
}

pub fn can_run_code_in_worktrees(file: &Path) -> String {
    format!(
        "It starts in your folder. In worktrees it stays off, because {} can run this repo's own code.",
        short_path(file)
    )
}

pub fn stays_off_in_this_scratch_folder(file: &Path) -> String {
    format!(
        "It stays off here, because {} can run the folder's own code.",
        short_path(file)
    )
}

pub fn stays_off_in_worktrees(file: &Path) -> String {
    format!(
        "It starts in your folder. In worktrees it stays off, because {} runs a program from this repo.",
        short_path(file)
    )
}

pub fn start(language: Language) -> String {
    format!("Start {}", name(language))
}

pub fn who_changed(file: &Path, by: Option<&str>) -> String {
    let file = short_path(file);
    match by {
        Some(arm) => format!("{arm} changed {file}"),
        None => format!("{file} changed"),
    }
}

pub fn why_it_stopped(language: Language, here: Here, own: RepoOrFolder) -> SharedString {
    let place = match (here, own) {
        (Here::YourFolder | Here::ReposPage, RepoOrFolder::Repo) => "your folder",
        (Here::YourFolder | Here::ReposPage, RepoOrFolder::Folder) | (Here::ScratchFolder, _) => {
            "this folder"
        }
        (Here::ArmsWorktree, _) => "this worktree",
    };
    format!(
        "This file picks which rustc and cargo run. They run in tako's sandbox, but they can still read most of your files and use the network. So tako stopped {} in {place} until you accept the change.",
        name(language)
    )
    .into()
}

pub fn not_now_keeps_it_off(language: Language) -> String {
    format!(
        "Not now keeps {} off here. You can still edit and save.",
        name(language)
    )
}

pub fn short_path(file: &Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    let folder = file.parent().and_then(Path::file_name);
    match folder {
        Some(folder) if folder == ".cargo" => {
            format!(".cargo/{}", name.to_string_lossy())
        }
        _ => name.to_string_lossy().into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_file_shows_its_name_and_a_cargo_config_its_folder() {
        assert_eq!(
            short_path(Path::new("native/rust-toolchain.toml")),
            "rust-toolchain.toml"
        );
        assert_eq!(
            short_path(Path::new("native/.cargo/config.toml")),
            ".cargo/config.toml"
        );
    }

    #[test]
    fn unsaved_answers_say_what_counts_until_you_save_them() {
        let off = |name| format!("These answers aren't saved yet. {name} is still off here.");
        assert_eq!(
            answers_not_saved_yet(Language::Rust, false),
            off("rust-analyzer")
        );
        assert_eq!(
            answers_not_saved_yet(Language::Typescript, false),
            off("TypeScript")
        );
        for language in [Language::Rust, Language::Typescript] {
            assert_eq!(
                answers_not_saved_yet(language, true),
                "These answers aren't saved yet. Your saved ones still count."
            );
        }
    }

    #[test]
    fn a_count_names_the_files_or_how_many_are_left_out() {
        assert_eq!(place_count(4, 4, 2), "4 in 2 files");
        assert_eq!(place_count(2, 2, 1), "2 in 1 file");
        assert_eq!(place_count(1_204, 500, 81), "500 of 1,204");
        assert_eq!(
            [used_in(1), used_in(1_204)],
            ["used in 1 place", "used in 1,204 places"]
        );
    }

    #[test]
    fn the_sentence_counts_the_program_files_and_names_who_changed_them() {
        let sentence = |files, changed, by| program_files(files, changed, by);
        assert_eq!(
            sentence(2, 0, None),
            "2 program files pick which programs run. Your answer accepts them as they are."
        );
        assert_eq!(
            sentence(2, 1, Some("Writer")),
            "Writer changed 1 of 2 program files. Your answer accepts them as they are."
        );
        assert_eq!(
            sentence(1, 0, None),
            "1 program file picks which programs run. Your answer accepts it as it is."
        );
    }
}
