use tako_protocol::language_server::{Language, LanguageServer, OffReason, ServerState};

use super::labels;
use super::problems::ProblemCount;
use crate::editor::labels::{NEW_TERMINAL_HERE, UNDO, UNDO_RENAME};
use crate::parts::status_line::StatusTone;
use tako_protocol::repo_or_folder::RepoOrFolder;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Choose,
    Change,
    ReviewTheFile,
    TrustTheRepo,
    Copy(String),
    TryAgain,
    OpenATerminal,
    UndoRename,
    UndoRefactoring,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerNote {
    pub text: String,
    pub tone: StatusTone,
    pub command: Option<String>,
    pub act: Option<Act>,
    pub opens_the_problems: bool,
}

impl Act {
    pub fn label(&self) -> &'static str {
        match self {
            Act::Choose => labels::CHOOSE,
            Act::Change => labels::CHANGE,
            Act::ReviewTheFile | Act::TrustTheRepo => labels::REVIEW,
            Act::Copy(_) => labels::COPY,
            Act::TryAgain => labels::TRY_AGAIN,
            Act::OpenATerminal => NEW_TERMINAL_HERE,
            Act::UndoRename => UNDO_RENAME,
            Act::UndoRefactoring => UNDO,
        }
    }
}

impl ServerNote {
    pub fn plain(text: impl Into<String>) -> ServerNote {
        ServerNote {
            text: text.into(),
            tone: StatusTone::Plain,
            command: None,
            act: None,
            opens_the_problems: false,
        }
    }

    fn with(self, act: Act) -> ServerNote {
        ServerNote {
            act: Some(act),
            ..self
        }
    }

    pub fn toned(self, tone: StatusTone) -> ServerNote {
        ServerNote { tone, ..self }
    }

    pub fn that_opens_the_problems(self) -> ServerNote {
        ServerNote {
            opens_the_problems: true,
            ..self
        }
    }
}

pub fn server_note(
    server: &LanguageServer,
    changed_by: Option<&str>,
    problems: ProblemCount,
    own: RepoOrFolder,
) -> ServerNote {
    let name = labels::name(server.language);
    match server.state {
        ServerState::Ask => {
            ServerNote::plain(format!("{name} is off until you choose")).with(Act::Choose)
        }
        ServerState::Off => off_note(server, own),
        ServerState::Changed => {
            let changed = server
                .file
                .as_deref()
                .map(|file| labels::who_changed(file, changed_by));
            let text = match changed {
                Some(changed) => format!("{name} is off. {changed}"),
                None => format!("{name} is off"),
            };
            ServerNote::plain(text).with(Act::ReviewTheFile)
        }
        ServerState::NotInstalled => not_installed_note(server),
        ServerState::Starting => {
            ServerNote::plain(labels::why_it_isnt_ready(server, own)).toned(StatusTone::Working)
        }
        ServerState::Running => running_note(server, problems),
        ServerState::Stopped => ServerNote::plain(format!(
            "{name} stopped to save memory. It starts again when you use it"
        )),
        ServerState::Failed => {
            let text = match &server.reason {
                Some(reason) => format!("{name} stopped: {reason}"),
                None => format!("{name} stopped"),
            };
            ServerNote::plain(text)
                .toned(StatusTone::Bad)
                .with(Act::TryAgain)
        }
    }
}

fn off_note(server: &LanguageServer, own: RepoOrFolder) -> ServerNote {
    let word = own.word();
    let name = labels::name(server.language);
    let reason = server.reason.as_deref().and_then(off_reason);
    let file = server.file.as_deref().map(labels::short_path);
    match (reason, file) {
        (Some(OffReason::Untrusted), _) => {
            ServerNote::plain(format!("{name} is off until you trust this {word}"))
                .with(Act::TrustTheRepo)
        }
        (Some(OffReason::ArmsWorktree), _) => {
            ServerNote::plain(format!("{name} is off in worktrees")).with(Act::Change)
        }
        (Some(OffReason::RustAnalyzerToml | OffReason::RepoProgram), Some(file)) => {
            ServerNote::plain(format!(
                "{name} is off. This {word}'s {file} can run its code"
            ))
            .with(Act::Change)
        }
        (
            Some(OffReason::YourChoice | OffReason::RustAnalyzerToml | OffReason::RepoProgram)
            | None,
            _,
        ) => ServerNote::plain(format!("{name} is off")).with(Act::Change),
    }
}

fn off_reason(name: &str) -> Option<OffReason> {
    serde_json::from_value(name.into()).ok()
}

fn not_installed_note(server: &LanguageServer) -> ServerNote {
    if server.lacks_your_shells_path() {
        let text = labels::cant_find_the_program(server.language);
        return ServerNote::plain(text).with(Act::TryAgain);
    }
    let text = format!(
        "{} isn't installed",
        labels::program_to_install(server.language)
    );
    ServerNote {
        command: server.install.clone(),
        act: server.install.clone().map(Act::Copy),
        ..ServerNote::plain(text)
    }
}

fn running_note(server: &LanguageServer, problems: ProblemCount) -> ServerNote {
    let count = labels::problem_count(problems.all);
    let checks_nothing = server.language == Language::Rust && !server.repo_code;
    let note = match (problems.all, checks_nothing) {
        (0, true) => ServerNote::plain(format!("{count} · cargo check is off")),
        (0, false) => ServerNote::plain(count).toned(StatusTone::Good),
        (_, _) if problems.has_an_error => ServerNote::plain(count).toned(StatusTone::Bad),
        (_, _) => ServerNote::plain(count).toned(StatusTone::Warning),
    };
    note.that_opens_the_problems()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::language_server::{LACKS_YOUR_SHELLS_PATH, LOOKING_FOR_THE_PROGRAM};

    use super::*;

    fn server(language: Language, state: ServerState) -> LanguageServer {
        LanguageServer {
            worktree: PathBuf::from("/work/sync-service"),
            language,
            program: "rust-analyzer".to_string(),
            state,
            reason: None,
            file: None,
            install: None,
            repo_code: false,
        }
    }

    fn off(reason: OffReason, file: Option<&str>) -> LanguageServer {
        LanguageServer {
            reason: Some(reason.name().to_string()),
            file: file.map(PathBuf::from),
            ..server(Language::Rust, ServerState::Off)
        }
    }

    fn note_in_a_repo(server: &LanguageServer) -> ServerNote {
        server_note(server, None, ProblemCount::default(), RepoOrFolder::Repo)
    }

    fn shown(server: &LanguageServer) -> (String, Option<&'static str>) {
        let note = note_in_a_repo(server);
        (note.text, note.act.map(|act| act.label()))
    }

    #[test]
    fn a_folder_with_no_repo_is_never_called_a_repo() {
        let text = |server: &LanguageServer| {
            server_note(server, None, ProblemCount::default(), RepoOrFolder::Folder).text
        };
        assert_eq!(
            text(&off(OffReason::Untrusted, None)),
            "rust-analyzer is off until you trust this folder"
        );
        assert_eq!(
            text(&off(OffReason::RepoProgram, Some(".cargo/config.toml"))),
            "rust-analyzer is off. This folder's .cargo/config.toml can run its code"
        );
        assert_eq!(
            text(&server(Language::Rust, ServerState::Starting)),
            "rust-analyzer is reading the folder…"
        );
    }

    #[test]
    fn each_reason_to_be_off_has_its_words_and_its_button() {
        let toml = Some("native/rust-analyzer.toml");
        let config = Some("native/.cargo/config.toml");
        let cases = [
            (
                off(OffReason::Untrusted, None),
                "rust-analyzer is off until you trust this repo",
                Some("Review"),
            ),
            (
                off(OffReason::YourChoice, None),
                "rust-analyzer is off",
                Some("Change"),
            ),
            (
                off(OffReason::ArmsWorktree, None),
                "rust-analyzer is off in worktrees",
                Some("Change"),
            ),
            (
                off(OffReason::RustAnalyzerToml, toml),
                "rust-analyzer is off. This repo's rust-analyzer.toml can run its code",
                Some("Change"),
            ),
            (
                off(OffReason::RepoProgram, config),
                "rust-analyzer is off. This repo's .cargo/config.toml can run its code",
                Some("Change"),
            ),
        ];
        for (server, text, button) in cases {
            assert_eq!(shown(&server), (text.to_string(), button));
        }
    }

    #[test]
    fn a_reason_this_app_doesnt_know_still_says_its_off() {
        let server = LanguageServer {
            reason: Some("a_newer_reason".to_string()),
            ..server(Language::Rust, ServerState::Off)
        };
        assert_eq!(
            shown(&server),
            ("rust-analyzer is off".to_string(), Some("Change"))
        );
    }

    #[test]
    fn a_changed_program_file_names_the_arm_when_tako_knows_it() {
        let server = LanguageServer {
            file: Some(PathBuf::from("native/rust-toolchain.toml")),
            ..server(Language::Rust, ServerState::Changed)
        };
        let text = |by| server_note(&server, by, ProblemCount::default(), RepoOrFolder::Repo).text;
        assert_eq!(
            text(Some("Writer")),
            "rust-analyzer is off. Writer changed rust-toolchain.toml"
        );
        assert_eq!(
            text(None),
            "rust-analyzer is off. rust-toolchain.toml changed"
        );
    }

    #[test]
    fn a_missing_program_comes_with_its_install_command() {
        let server = LanguageServer {
            install: Some("npm install -g typescript".to_string()),
            ..server(Language::Typescript, ServerState::NotInstalled)
        };
        let note = note_in_a_repo(&server);
        assert_eq!(note.text, "TypeScript 7 isn't installed");
        assert_eq!(note.command.as_deref(), Some("npm install -g typescript"));
        let copy = Act::Copy("npm install -g typescript".to_string());
        assert_eq!(note.act, Some(copy));
    }

    #[test]
    fn a_program_that_tako_looks_for_or_cant_find_says_so() {
        let shown_with = |language, state, reason: &str| {
            note_in_a_repo(&LanguageServer {
                reason: Some(reason.to_string()),
                ..server(language, state)
            })
        };
        let looking = |language| {
            let note = shown_with(language, ServerState::Starting, LOOKING_FOR_THE_PROGRAM);
            assert_eq!(note.tone, StatusTone::Working);
            note.text
        };
        assert_eq!(looking(Language::Rust), "Looking for rust-analyzer…");
        assert_eq!(looking(Language::Typescript), "Looking for TypeScript 7…");
        let missing = shown_with(
            Language::Rust,
            ServerState::NotInstalled,
            LACKS_YOUR_SHELLS_PATH,
        );
        assert_eq!(
            missing.text,
            "tako can't find rust-analyzer: it couldn't read your shell's PATH"
        );
        assert_eq!((missing.command, missing.act), (None, Some(Act::TryAgain)));
    }

    #[test]
    fn rust_never_says_no_problems_while_cargo_check_is_off() {
        let rust = server(Language::Rust, ServerState::Running);
        let typescript = server(Language::Typescript, ServerState::Running);
        let checked = LanguageServer {
            repo_code: true,
            ..rust.clone()
        };
        let note = |server: &LanguageServer| {
            let note = note_in_a_repo(server);
            (note.text, note.tone)
        };
        assert_eq!(
            note(&rust),
            (
                "No problems · cargo check is off".to_string(),
                StatusTone::Plain
            )
        );
        let none = ("No problems".to_string(), StatusTone::Good);
        assert_eq!(note(&checked), none);
        assert_eq!(note(&typescript), none);
    }

    #[test]
    fn the_count_is_red_only_when_a_problem_is_an_error() {
        let rust = server(Language::Rust, ServerState::Running);
        let note = |all, has_an_error| {
            let problems = ProblemCount { all, has_an_error };
            let note = server_note(&rust, None, problems, RepoOrFolder::Repo);
            (note.text, note.tone)
        };
        let warning = ("1 problem".to_string(), StatusTone::Warning);
        assert_eq!(note(1, false), warning);
        let error = ("1,200 problems".to_string(), StatusTone::Bad);
        assert_eq!(note(1_200, true), error);
    }

    #[test]
    fn a_server_that_works_waits_or_stopped_says_so() {
        let text = |state| note_in_a_repo(&server(Language::Rust, state)).text;
        assert_eq!(
            text(ServerState::Starting),
            "rust-analyzer is reading the repo…"
        );
        assert_eq!(
            text(ServerState::Stopped),
            "rust-analyzer stopped to save memory. It starts again when you use it"
        );
        let failed = LanguageServer {
            reason: Some("memory allocation of 1610612736 bytes failed".to_string()),
            ..server(Language::Rust, ServerState::Failed)
        };
        assert_eq!(
            shown(&failed),
            (
                "rust-analyzer stopped: memory allocation of 1610612736 bytes failed".to_string(),
                Some("Try again")
            )
        );
    }
}
