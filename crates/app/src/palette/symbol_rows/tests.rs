use tako_protocol::language_server::{
    LOOKING_FOR_THE_PROGRAM, Language, LanguageServer, LanguageServerFoundSymbols, SymbolKind,
    TextPlace,
};
use tako_protocol::storage::RepoId;

use super::*;
use crate::labels::scratch::THE_SCRATCH_FOLDER;
use crate::palette::rows::only_new_session_matches;
use crate::sessions::folder_name;

fn list(typed: &str, shown: &ShownSymbols) -> Result<Group, Instead> {
    super::list(typed, shown, &folder_name)
}

fn server(repo: &str, language: Language, state: ServerState) -> SearchedServer {
    SearchedServer {
        server: LanguageServer {
            worktree: Path::new("/work").join(repo),
            language,
            program: String::new(),
            state,
            reason: None,
            file: None,
            install: None,
            repo_code: false,
        },
        folder: Path::new("/work").join(repo),
        repo: Some(RepoId(format!("example.com/acme/{repo}"))),
        no_answer: false,
    }
}

fn rust(state: ServerState) -> SearchedServer {
    server("api", Language::Rust, state)
}

fn typescript(repo: &str) -> SearchedServer {
    server(repo, Language::Typescript, ServerState::Running)
}

fn symbol(name: &str, path: &str) -> RepoSymbol {
    RepoSymbol {
        name: name.to_string(),
        kind: SymbolKind::EnumMember,
        path: Path::new("/work").join(path),
        at: TextPlace { line: 3, column: 7 },
    }
}

fn found(text: &str, servers: Vec<SearchedServer>, symbols: Vec<RepoSymbol>) -> ShownSymbols {
    ShownSymbols::Found(FoundSymbols {
        session: SessionId("api".to_string()),
        text: text.to_string(),
        answer: LanguageServerFoundSymbols { symbols, servers },
    })
}

fn message(title: &str, detail: &str) -> Result<Group, Instead> {
    let detail = Some(detail.to_string()).filter(|detail| !detail.is_empty());
    Err(Instead::message(title, detail))
}

const FINDING: Result<Group, Instead> = Err(Instead::Finding("Finding symbols…"));

fn stopped(error: &str) -> Note {
    Note::ErrorToTryAgain {
        error: error.to_string(),
        again: Again::Server(ServerKey {
            worktree: PathBuf::from("/work/api"),
            language: Language::Rust,
        }),
    }
}

fn asleep() -> Note {
    Note::StoppedServer {
        detail: "rust-analyzer stopped to save memory, so no symbols from api show.".to_string(),
        server: ServerKey {
            worktree: PathBuf::from("/work/api"),
            language: Language::Rust,
        },
    }
}

#[test]
fn a_row_says_the_kind_the_repo_and_the_path_in_it() {
    let servers = vec![typescript("web")];
    let shown = found("push", servers, vec![symbol("Pushed", "web/src/sync.ts")]);
    let group = list("push", &shown).unwrap();
    assert_eq!((group.count, group.more), (None, None));
    let row = &group.rows[0];
    assert_eq!(row.title, "Pushed");
    assert_eq!(row.detail.as_deref(), Some("src/sync.ts"));
    assert_eq!(row.badges, ["example.com/acme/web"]);
    let Pick::Symbol(symbol) = &row.pick else {
        panic!("the row isn't a symbol");
    };
    assert_eq!(symbol.word, "enum member");
    assert_eq!(symbol.file.path, Path::new("/work/web/src/sync.ts"));
    assert_eq!(symbol.file.at, Some(TextPlace { line: 3, column: 7 }));
}

#[test]
fn a_repo_in_another_repo_names_its_own_files() {
    let inner = SearchedServer {
        server: LanguageServer {
            worktree: PathBuf::from("/work/web/vendor/api"),
            ..rust(ServerState::Running).server
        },
        ..rust(ServerState::Running)
    };
    let symbols = vec![symbol("retry", "web/vendor/api/src/retry.rs")];
    let group = list("re", &found("re", vec![typescript("web"), inner], symbols)).unwrap();
    assert_eq!(group.rows[0].detail.as_deref(), Some("src/retry.rs"));
    assert_eq!(group.rows[0].badges, ["example.com/acme/api"]);
}

#[test]
fn before_you_type_it_names_each_repo_once() {
    let servers = || {
        vec![
            typescript("web"),
            server("web", Language::Rust, ServerState::Running),
            rust(ServerState::Starting),
        ]
    };
    let title = "Type the name of a function, a type, or a constant.";
    assert_eq!(
        list(" ", &found("", servers(), Vec::new())),
        message(title, "tako looks in web and api.")
    );
    let old = found("push", servers(), vec![symbol("push", "web/sync.ts")]);
    assert_eq!(list("", &old), message(title, "tako looks in web and api."));
    assert_eq!(list("", &ShownSymbols::Finding), message(title, ""));
}

#[test]
fn a_server_that_never_ran_leaves_no_note() {
    for state in [
        ServerState::Ask,
        ServerState::Off,
        ServerState::Changed,
        ServerState::NotInstalled,
    ] {
        let title = "No language server runs in this session";
        let detail = "Symbols come from one. It starts when you open a Rust or TypeScript file.";
        let only = found("retry", vec![rust(state)], Vec::new());
        assert_eq!(list("retry", &only), message(title, detail), "{state:?}");
        assert_eq!(list("", &only), message(title, detail), "{state:?}");
        let symbols = vec![symbol("retry", "web/net.ts")];
        let one_runs = found("retry", vec![typescript("web"), rust(state)], symbols);
        assert_eq!(list("retry", &one_runs).unwrap().notes, [], "{state:?}");
    }
}

#[test]
fn a_note_says_why_a_repo_is_missing() {
    let silent = SearchedServer {
        no_answer: true,
        ..rust(ServerState::Running)
    };
    let no_symbols = "so no symbols from api show.";
    let looked_for = SearchedServer {
        server: LanguageServer {
            reason: Some(LOOKING_FOR_THE_PROGRAM.to_string()),
            ..rust(ServerState::Starting).server
        },
        ..rust(ServerState::Starting)
    };
    for (missing, note) in [
        (
            looked_for,
            Note::Detail("Looking for rust-analyzer…".to_string()),
        ),
        (
            rust(ServerState::Starting),
            Note::Detail("rust-analyzer is reading api…".to_string()),
        ),
        (rust(ServerState::Stopped), asleep()),
        (
            rust(ServerState::Failed),
            stopped(&format!("rust-analyzer stopped, {no_symbols}")),
        ),
        (
            silent,
            Note::ErrorToTryAgain {
                error: format!("rust-analyzer didn't answer, {no_symbols}"),
                again: Again::Symbols,
            },
        ),
    ] {
        let symbols = vec![symbol("retry", "web/net.ts")];
        let some = found("retry", vec![typescript("web"), missing.clone()], symbols);
        let group = list("retry", &some).unwrap();
        assert_eq!(
            (group.rows.len(), &group.notes[..]),
            (1, &[note.clone()][..])
        );
        let none = found(
            "retry",
            vec![typescript("web"), missing.clone()],
            Vec::new(),
        );
        let nothing_found = Note::Detail("No symbol matches “retry”".to_string());
        assert_eq!(
            list("retry", &none).unwrap().notes,
            [nothing_found, note.clone()]
        );
        let alone = found("retry", vec![missing], Vec::new());
        assert_eq!(list("retry", &alone).unwrap().notes, [note]);
    }
}

#[test]
fn before_you_type_a_stopped_server_offers_to_start() {
    let shown = found("", vec![rust(ServerState::Stopped)], Vec::new());
    assert_eq!(list("", &shown).unwrap().notes, [asleep()]);
}

#[test]
fn it_says_nothing_matches_only_when_that_is_sure() {
    let none = |text: &str| found(text, vec![typescript("web")], Vec::new());
    let detail = "⇧⌘F looks for it in the text of every file.";
    let nothing = message("No symbol matches “retyr”", detail);
    assert_eq!(list("retyr", &none("retyr")), nothing);
    assert_eq!(list("retyr", &none("rety")), nothing);
    assert_eq!(list("retry", &none("retyr")), FINDING);
    assert_eq!(list("retry", &none("")), FINDING);
    assert_eq!(list("retry", &ShownSymbols::Finding), FINDING);
}

#[test]
fn the_other_states_say_what_to_do() {
    assert_eq!(
        list("retry", &ShownSymbols::NoSession),
        message(
            "Open a session first",
            "tako looks in the files of a session."
        )
    );
    assert_eq!(
        list("retry", &ShownSymbols::WaitForTakod),
        message("Waiting for takod…", "")
    );
    let failed = list("retry", &ShownSymbols::Failed("a sample error".to_string()));
    let error = Note::ErrorToTryAgain {
        error: "tako can't find symbols: a sample error".to_string(),
        again: Again::Symbols,
    };
    assert_eq!(failed.unwrap().notes, [error]);
}

#[test]
fn the_first_symbols_say_when_there_are_more() {
    let symbols = |count: usize| {
        let names = (0..count).map(|index| symbol(&format!("retry{index}"), "web/net.ts"));
        let servers = vec![typescript("web"), rust(ServerState::Stopped)];
        first_symbols(&found("retry", servers, names.collect()))
    };
    assert_eq!(symbols(0), None);
    let all = symbols(5).unwrap();
    assert_eq!((all.rows.len(), all.more), (5, None));
    let first = symbols(6).unwrap();
    assert_eq!((first.rows.len(), first.more), (5, Some("⌘T shows more")));
    assert_eq!((first.count, first.notes), (None, Vec::new()));
}

#[test]
fn an_enter_still_waits_for_the_files_when_symbols_come_first() {
    let shown = found(
        "retry",
        vec![rust(ServerState::Running)],
        vec![symbol("retry", "api/a.rs")],
    );
    assert!(only_new_session_matches(&[first_symbols(&shown).unwrap()]));
}

#[test]
fn a_scratch_folder_goes_by_no_name() {
    let name = |_: &Path| THE_SCRATCH_FOLDER.to_string();
    let shown = found("", vec![rust(ServerState::Starting)], Vec::new());
    let listed = super::list("", &shown, &name);
    let looks_in = "tako looks in the scratch folder.";
    assert_eq!(
        listed,
        message(
            "Type the name of a function, a type, or a constant.",
            looks_in
        )
    );
}
