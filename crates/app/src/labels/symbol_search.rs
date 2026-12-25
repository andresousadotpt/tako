use super::all_of;
use crate::editor::language_server::program_name;
use tako_protocol::language_server::Language;
use tako_protocol::repo_or_folder::RepoOrFolder;

pub const SYMBOLS: &str = "Symbols";
pub const TYPE_THE_NAME: &str = "Type the name of a function, a type, or a constant.";
pub const FINDING_SYMBOLS: &str = "Finding symbols…";
pub const START_IT_AGAIN: &str = "Start it again";
pub const SHOWS_MORE: &str = "⌘T shows more";
pub const TEXT_SEARCH_LOOKS_FOR_IT: &str = "⇧⌘F looks for it in the text of every file.";
pub const NO_SERVER_RUNS_HERE: &str = "No language server runs in this session";
pub const WHERE_SYMBOLS_COME_FROM: &str =
    "Symbols come from one. It starts when you open a Rust or TypeScript file.";

pub const fn symbols_in(own: RepoOrFolder) -> &'static str {
    match own {
        RepoOrFolder::Repo => "Symbols in the repo",
        RepoOrFolder::Folder => "Symbols in the folder",
    }
}

pub fn looks_in(repos: &[String]) -> String {
    format!("tako looks in {}.", all_of(repos))
}

pub fn no_symbol_matches(text: &str) -> String {
    format!("No symbol matches “{text}”")
}

pub fn is_reading(language: Language, repo: &str) -> String {
    format!("{} is reading {repo}…", program_name(language))
}

pub fn has_stopped(language: Language, repo: &str) -> String {
    let program = program_name(language);
    format!("{program} stopped, so no symbols from {repo} show.")
}

pub fn stopped_to_save_memory(language: Language, repo: &str) -> String {
    let program = program_name(language);
    format!("{program} stopped to save memory, so no symbols from {repo} show.")
}

pub fn gave_no_answer(language: Language, repo: &str) -> String {
    let program = program_name(language);
    format!("{program} didn't answer, so no symbols from {repo} show.")
}

pub fn cant_start(language: Language, error: &str) -> String {
    format!("tako can't start {}: {error}", program_name(language))
}

pub fn cant_find_symbols(error: &str) -> String {
    format!("tako can't find symbols: {error}")
}
