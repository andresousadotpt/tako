use std::iter;

use serde_json::json;
use tako_protocol::code::INTERNAL_ERROR;
use tako_protocol::file::{FileWithText, LineWithText, TextFound};
use tako_protocol::language_server::{
    Language, LanguageServer, LanguageServerFoundSymbols, RepoSymbol, SearchedServer, ServerState,
    SymbolKind, TextPlace,
};
use tako_protocol::storage::RepoId;

use super::palette_stage::{LEFT, REPOS, RIGHT, Shown, Stage, preview_card, render_card};
use super::*;
use crate::palette::view::{OnlyGroup, PAUSE_IN_TYPING};

const MOCKUP: &str = "code-intelligence/147-palette-symbols.png";
const STOPPED_MOCKUP: &str = "code-intelligence/201-server-stopped-to-save-memory.png";
const SYNC: &str = REPOS[0];
const WEB: &str = REPOS[1];
const API: &str = REPOS[2];

type Symbol = (&'static str, SymbolKind, &'static str, &'static str);

const SYMBOLS: [Symbol; 5] = [
    ("withRetry", SymbolKind::Function, SYNC, "lib/net.ts"),
    ("RetryState", SymbolKind::Type, WEB, "src/api/state.ts"),
    (
        "useRetryState",
        SymbolKind::Function,
        WEB,
        "src/api/state.ts",
    ),
    ("retry", SymbolKind::Module, API, "src/retry.rs"),
    (
        "retry_after",
        SymbolKind::Function,
        API,
        "src/http/limits.rs",
    ),
];
const ONE_MORE: Symbol = ("MAX_RETRIES", SymbolKind::Constant, API, "src/retry.rs");
const LONG: Symbol = (
    "useRetryStateForEverySessionThatWaitsForTheRateLimitOfItsAgent",
    SymbolKind::Function,
    WEB,
    "src/features/sessions/limits/hooks/use-retry-state-for-every-session.ts",
);

struct Look {
    typed: &'static str,
    symbols: Vec<Symbol>,
    api: ServerState,
    api_answers: bool,
    others: ServerState,
    place: Shown,
    act: fn(&mut Stage),
}

impl Look {
    fn typed(typed: &'static str) -> Look {
        Look {
            typed,
            symbols: Vec::new(),
            api: ServerState::Running,
            api_answers: true,
            others: ServerState::Running,
            place: Shown::OnlyOneGroup,
            act: |_| {},
        }
    }

    fn with_symbols() -> Look {
        Look {
            symbols: SYMBOLS.to_vec(),
            ..Look::typed("retry")
        }
    }

    fn without_api(api: ServerState) -> Look {
        Look {
            symbols: SYMBOLS[..3].to_vec(),
            api,
            ..Look::typed("retry")
        }
    }

    fn found(&self, root: &Path) -> LanguageServerFoundSymbols {
        let symbols = self
            .symbols
            .iter()
            .map(|(name, kind, repo, path)| RepoSymbol {
                name: name.to_string(),
                kind: *kind,
                path: root.join(repo).join(path),
                at: TextPlace { line: 5, column: 0 },
            });
        let servers = REPOS.map(|repo| self.server(repo, root));
        LanguageServerFoundSymbols {
            symbols: symbols.collect(),
            servers: servers.to_vec(),
        }
    }

    fn server(&self, repo: &str, root: &Path) -> SearchedServer {
        let (language, state) = if repo == API {
            (Language::Rust, self.api)
        } else {
            (Language::Typescript, self.others)
        };
        SearchedServer {
            server: LanguageServer {
                worktree: root.join(repo),
                language,
                program: String::new(),
                state,
                reason: None,
                file: None,
                install: None,
                repo_code: false,
            },
            folder: root.join(repo),
            repo: Some(repo_id(repo)),
            no_answer: repo == API && !self.api_answers,
        }
    }
}

fn repo_id(repo: &str) -> RepoId {
    RepoId(format!("github.com/acme/{repo}"))
}

fn pause(stage: &mut Stage) {
    stage.cx.advance_clock(PAUSE_IN_TYPING);
    stage.cx.run_until_parked();
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut stage = Stage::start(mode, look.place);
    stage.takod.set_found_symbols(look.found(&stage.root));
    let file = json!({
        "folder": stage.root.join(API), "path": "src/retry.rs", "repo": repo_id(API),
    });
    let files = json!({ "files": [file], "failed": [], "cut_short": [] });
    stage.takod.set_reply(method::FILE_FIND, files);
    stage.open_the_palette(look.place, OnlyGroup::Symbols);
    if look.typed.is_empty() {
        stage.cx.run_until_parked();
    } else {
        stage.write(look.typed);
    }
    if look.place == Shown::EveryGroup {
        find_text(&stage);
    }
    pause(&mut stage);
    (look.act)(&mut stage);
    stage.picture()
}

fn find_text(stage: &Stage) {
    let lines = [
        (
            SYNC,
            "test/net.test.ts",
            14,
            "expect(await retry(push)).toBe(3)",
        ),
        (
            API,
            "src/http/client.rs",
            88,
            "let wait = retry_after(&response)?;",
        ),
    ];
    let files = lines.map(|(repo, path, line, text)| {
        let start = text.find("retry").expect("the line has the text");
        let at = TextPlace {
            line: line - 1,
            column: 0,
        };
        let lit = iter::once(start..start + "retry".len());
        FileWithText {
            folder: stage.root.join(repo),
            path: PathBuf::from(path),
            repo: Some(repo_id(repo)),
            matches: vec![LineWithText::new(at, text.to_string(), lit)],
        }
    });
    stage.takod.tell_text_found(TextFound {
        search: stage.takod.newest_text_search(),
        files: files.to_vec(),
        searching: Vec::new(),
        failed: Vec::new(),
        cut_short: true,
        done: true,
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn repo_symbols_screens() {
    let preview = |name: &str, drawn: (f32, f32), height: f32, look: &Look| {
        let name = format!("147-{name}");
        preview_card(&name, MOCKUP, drawn, height, |mode| render_look(mode, look));
    };
    let every_group = Look {
        symbols: SYMBOLS.into_iter().chain([ONE_MORE]).collect(),
        place: Shown::EveryGroup,
        ..Look::typed("retry")
    };
    preview("every-group", (LEFT, 148.), 508., &every_group);
    preview("symbols", (RIGHT, 148.), 508., &Look::with_symbols());
    preview("empty", (LEFT, 707.), 230., &Look::typed(""));
    preview("no-match", (RIGHT, 707.), 230., &Look::typed("retyr"));
    let reading = Look::without_api(ServerState::Starting);
    preview("reading", (LEFT, 987.), 346., &reading);
    let stopped = Look::without_api(ServerState::Failed);
    preview("stopped", (RIGHT, 987.), 346., &stopped);
    let finding = Look {
        act: |stage| stage.write("ret"),
        ..Look::typed("")
    };
    preview("finding", (LEFT, 1383.), 230., &finding);
    let no_server = Look {
        api: ServerState::Ask,
        others: ServerState::Ask,
        ..Look::typed("retry")
    };
    preview("no-server", (RIGHT, 1383.), 230., &no_server);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn repo_symbols_screens_with_a_server_that_stopped_to_save_memory() {
    let some = Look::without_api(ServerState::Stopped);
    let none = Look {
        symbols: Vec::new(),
        ..Look::without_api(ServerState::Stopped)
    };
    for (name, left, look) in [("201-some", LEFT, some), ("201-none", RIGHT, none)] {
        preview_card(name, STOPPED_MOCKUP, (left, 148.), 346., |mode| {
            render_look(mode, &look)
        });
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn repo_symbols_screens_with_no_mockup() {
    let render = |name: &str, height: f32, look: &Look| {
        render_card(name, height, |mode| render_look(mode, look));
    };
    let in_the_panel = Look {
        place: Shown::Panel,
        ..Look::with_symbols()
    };
    render("symbols-in-the-panel", 340., &in_the_panel);
    let without_a_session = Look {
        place: Shown::WithoutASession,
        ..Look::typed("")
    };
    render("symbols-without-a-session", 230., &without_a_session);
    let takod_down = Look {
        act: Stage::lose_takod,
        ..Look::with_symbols()
    };
    render("symbols-takod-down", 230., &takod_down);
    let fails = Look {
        act: |stage| {
            let error = RpcError::new(INTERNAL_ERROR, "a sample error");
            let takod = &stage.takod;
            takod.fail_with(method::LANGUAGE_SERVER_FIND_SYMBOLS, error);
            stage.write("retries");
            pause(stage);
        },
        ..Look::with_symbols()
    };
    render("symbols-search-fails", 230., &fails);
    let no_answer = Look {
        api_answers: false,
        ..Look::without_api(ServerState::Running)
    };
    render("symbols-no-answer", 346., &no_answer);
    let none_and_a_server_stopped = Look {
        symbols: Vec::new(),
        ..Look::without_api(ServerState::Failed)
    };
    render("symbols-none-and-stopped", 230., &none_and_a_server_stopped);
    let long_names = Look {
        symbols: vec![LONG, SYMBOLS[0]],
        ..Look::typed("retry")
    };
    render("symbols-long-names", 280., &long_names);
    let many = Look {
        symbols: SYMBOLS.repeat(4),
        ..Look::typed("retry")
    };
    render("symbols-scroll", 640., &many);
}
