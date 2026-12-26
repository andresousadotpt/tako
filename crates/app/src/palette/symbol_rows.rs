use std::path::{Path, PathBuf};

use gpui_kit_assets::IconName;
use tako_protocol::language_server::{RepoSymbol, SearchedServer, ServerState};
use tako_protocol::types::SessionId;

use crate::connection::ServerKey;
use crate::editor::language_server::looking_for;
use crate::editor::symbols::labels::word_for;
use crate::labels;
use crate::labels::symbol_search as text;
use crate::labels::text_search::LOOKS_IN_A_SESSION;
use crate::palette::instead::Instead;
use crate::palette::rows::{
    Again, Group, Mark, NameOf, Note, Pick, PickedFile, ROWS_PER_GROUP, Row, badge_of, on_one_line,
};
use crate::palette::symbol_search::{FoundSymbols, ShownSymbols};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedSymbol {
    pub file: PickedFile,
    pub name: String,
    pub word: &'static str,
}

pub fn first_symbols(shown: &ShownSymbols) -> Option<Group> {
    let ShownSymbols::Found(found) = shown else {
        return None;
    };
    let symbols = &found.answer.symbols;
    let has_more = symbols.len() > ROWS_PER_GROUP;
    (!symbols.is_empty()).then(|| Group {
        rows: rows(found).take(ROWS_PER_GROUP).collect(),
        more: has_more.then_some(text::SHOWS_MORE),
        ..Group::with_heading(text::SYMBOLS)
    })
}

pub fn list(typed: &str, shown: &ShownSymbols, name: NameOf<'_>) -> Result<Group, Instead> {
    let typed = typed.trim();
    match shown {
        ShownSymbols::NoSession => Err(Instead::message(
            labels::OPEN_A_SESSION_FIRST,
            Some(LOOKS_IN_A_SESSION.to_string()),
        )),
        ShownSymbols::WaitForTakod => Err(Instead::message(labels::WAITING_FOR_TAKOD, None)),
        ShownSymbols::Failed(error) => Ok(Group {
            notes: vec![Note::ErrorToTryAgain {
                error: text::cant_find_symbols(error),
                again: Again::Symbols,
            }],
            ..Group::with_heading(text::SYMBOLS)
        }),
        ShownSymbols::Nothing | ShownSymbols::Finding if typed.is_empty() => {
            Err(Instead::message(text::TYPE_THE_NAME, None))
        }
        ShownSymbols::Nothing | ShownSymbols::Finding => {
            Err(Instead::Finding(text::FINDING_SYMBOLS))
        }
        ShownSymbols::Found(found) => list_found(typed, found, name),
    }
}

fn list_found(typed: &str, found: &FoundSymbols, name: NameOf<'_>) -> Result<Group, Instead> {
    let servers = &found.answer.servers;
    if !servers.iter().any(has_run) {
        return Err(Instead::message(
            text::NO_SERVER_RUNS_HERE,
            Some(text::WHERE_SYMBOLS_COME_FROM.to_string()),
        ));
    }
    let notes: Vec<Note> = servers
        .iter()
        .filter_map(|searched| note(searched, name))
        .collect();
    let repos = repos_to_look_in(servers, name);
    if typed.is_empty() && !repos.is_empty() {
        let looks_in = text::looks_in(&repos);
        return Err(Instead::message(text::TYPE_THE_NAME, Some(looks_in)));
    }
    let rows: Vec<Row> = if typed.is_empty() {
        Vec::new()
    } else {
        rows(found).collect()
    };
    if !rows.is_empty() || typed.is_empty() {
        return Ok(Group {
            rows,
            notes,
            ..Group::with_heading(text::SYMBOLS)
        });
    }
    if !answers_for(typed, found) {
        return Err(Instead::Finding(text::FINDING_SYMBOLS));
    }
    let no_symbol_matches = text::no_symbol_matches(typed);
    if notes.is_empty() {
        let detail = text::TEXT_SEARCH_LOOKS_FOR_IT.to_string();
        return Err(Instead::message(&no_symbol_matches, Some(detail)));
    }
    let nothing_found = servers
        .iter()
        .any(has_answered)
        .then_some(Note::Detail(no_symbol_matches));
    Ok(Group {
        notes: nothing_found.into_iter().chain(notes).collect(),
        ..Group::with_heading(text::SYMBOLS)
    })
}

fn answers_for(typed: &str, found: &FoundSymbols) -> bool {
    !found.text.is_empty() && typed.starts_with(&found.text)
}

fn has_run(server: &SearchedServer) -> bool {
    matches!(
        server.server.state,
        ServerState::Running | ServerState::Starting | ServerState::Stopped | ServerState::Failed
    )
}

fn has_answered(server: &SearchedServer) -> bool {
    server.server.state == ServerState::Running && !server.no_answer
}

fn repos_to_look_in(servers: &[SearchedServer], name: NameOf<'_>) -> Vec<String> {
    let mut folders: Vec<&PathBuf> = Vec::new();
    for server in servers {
        let runs = matches!(
            server.server.state,
            ServerState::Running | ServerState::Starting
        );
        if runs && !folders.contains(&&server.folder) {
            folders.push(&server.folder);
        }
    }
    folders.into_iter().map(|folder| name(folder)).collect()
}

fn note(searched: &SearchedServer, name: NameOf<'_>) -> Option<Note> {
    let SearchedServer { server, folder, .. } = searched;
    let repo = name(folder);
    match server.state {
        ServerState::Starting if server.is_being_looked_for() => {
            Some(Note::Detail(looking_for(server.language)))
        }
        ServerState::Starting => Some(Note::Detail(text::is_reading(server.language, &repo))),
        ServerState::Stopped => Some(Note::StoppedServer {
            detail: text::stopped_to_save_memory(server.language, &repo),
            server: ServerKey::of(server),
        }),
        ServerState::Failed => Some(Note::ErrorToTryAgain {
            error: text::has_stopped(server.language, &repo),
            again: Again::Server(ServerKey::of(server)),
        }),
        ServerState::Running if searched.no_answer => Some(Note::ErrorToTryAgain {
            error: text::gave_no_answer(server.language, &repo),
            again: Again::Symbols,
        }),
        ServerState::Running
        | ServerState::Ask
        | ServerState::Off
        | ServerState::Changed
        | ServerState::NotInstalled => None,
    }
}

fn rows(found: &FoundSymbols) -> impl Iterator<Item = Row> {
    let servers = &found.answer.servers;
    let symbols = found.answer.symbols.iter();
    symbols.map(|symbol| row(&found.session, symbol, server_of(&symbol.path, servers)))
}

fn server_of<'a>(path: &Path, servers: &'a [SearchedServer]) -> Option<&'a SearchedServer> {
    servers
        .iter()
        .filter(|server| path.starts_with(&server.server.worktree))
        .max_by_key(|server| server.server.worktree.components().count())
}

fn row(session: &SessionId, symbol: &RepoSymbol, server: Option<&SearchedServer>) -> Row {
    let path_in_repo = server
        .and_then(|server| symbol.path.strip_prefix(&server.server.worktree).ok())
        .unwrap_or(&symbol.path);
    let badge = server.map(|server| badge_of(server.repo.as_ref(), &server.folder));
    Row {
        pick: Pick::Symbol(PickedSymbol {
            file: PickedFile {
                session: session.clone(),
                path: symbol.path.clone(),
                at: Some(symbol.at),
            },
            name: symbol.name.clone(),
            word: word_for(symbol.kind),
        }),
        mark: Mark::Icon(IconName::Braces),
        title: symbol.name.clone(),
        detail: Some(on_one_line(path_in_repo)),
        badges: badge.into_iter().collect(),
        waits: false,
        card: false,
    }
}

#[cfg(test)]
mod tests;
