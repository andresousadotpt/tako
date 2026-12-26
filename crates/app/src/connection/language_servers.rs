use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::ghost_prediction::{GhostPrediction, GhostPredictionAskParams};
use tako_protocol::language_server::{
    EditSet, Language, LanguageServer, LanguageServerCalls, LanguageServerCallsParams,
    LanguageServerCanRename, LanguageServerCanRenameParams, LanguageServerChoices,
    LanguageServerChoicesParams, LanguageServerChooseParams, LanguageServerColors,
    LanguageServerColorsParams, LanguageServerCompleteParams, LanguageServerCompletion,
    LanguageServerCompletionDocs, LanguageServerCompletionDocsParams, LanguageServerEditParams,
    LanguageServerFindSymbolsParams, LanguageServerFixes, LanguageServerFixesParams,
    LanguageServerFoundSymbols, LanguageServerHints, LanguageServerHintsParams,
    LanguageServerHover, LanguageServerHoverParams, LanguageServerMakeEditsParams,
    LanguageServerOpenParams, LanguageServerPlaces, LanguageServerPlacesParams,
    LanguageServerSameSymbol, LanguageServerSameSymbolParams, LanguageServerSignature,
    LanguageServerSignatureParams, LanguageServerStartParams, LanguageServerSymbols,
    LanguageServerSymbolsParams,
};
use tako_protocol::types::Empty;

use super::Connection;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ServerKey {
    pub worktree: PathBuf,
    pub language: Language,
}

#[derive(Debug, Default)]
pub struct LanguageServers {
    known: HashMap<ServerKey, Known>,
    changes: u64,
}

#[derive(Debug)]
struct Known {
    server: LanguageServer,
    changed_at: u64,
}

#[derive(Debug, Clone, Copy)]
struct AskedAt(u64);

impl ServerKey {
    pub fn of(server: &LanguageServer) -> ServerKey {
        ServerKey {
            worktree: server.worktree.clone(),
            language: server.language,
        }
    }
}

impl LanguageServers {
    pub fn get(&self, key: &ServerKey) -> Option<&LanguageServer> {
        self.known.get(key).map(|known| &known.server)
    }

    fn asked_now(&self) -> AskedAt {
        AskedAt(self.changes)
    }

    fn changed(&mut self, server: LanguageServer) {
        self.changes += 1;
        let changed_at = self.changes;
        self.known
            .insert(ServerKey::of(&server), Known { server, changed_at });
    }

    fn answered(&mut self, server: LanguageServer, asked: AskedAt) {
        let key = ServerKey::of(&server);
        let changed_since = self
            .known
            .get(&key)
            .is_some_and(|known| known.changed_at > asked.0);
        if !changed_since {
            let changed_at = asked.0;
            self.known.insert(key, Known { server, changed_at });
        }
    }
}

impl Connection {
    pub fn language_server(&self, key: &ServerKey) -> Option<&LanguageServer> {
        self.language_servers.get(key)
    }

    pub fn language_server_changes(&self) -> u64 {
        self.language_servers.changes
    }

    pub(super) fn language_server_changed(
        &mut self,
        server: LanguageServer,
        cx: &mut Context<Connection>,
    ) {
        self.language_servers.changed(server);
        cx.notify();
    }

    fn note_the_server(
        &mut self,
        answer: Task<Result<LanguageServer, CallError>>,
        cx: &mut Context<Connection>,
    ) -> Task<Result<ServerKey, CallError>> {
        let (asked, generation) = (self.language_servers.asked_now(), self.generation);
        cx.spawn(async move |this, cx| {
            let server = answer.await?;
            this.update(cx, |connection, cx| {
                if connection.generation != generation {
                    return Err(CallError::Closed);
                }
                let key = ServerKey::of(&server);
                connection.language_servers.answered(server, asked);
                cx.notify();
                Ok(key)
            })
            .unwrap_or(Err(CallError::Closed))
        })
    }

    pub fn open_text(
        &mut self,
        params: LanguageServerOpenParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<ServerKey, CallError>> {
        let opening = self.call(cx, move |takod| takod.open_text(&params));
        self.note_the_server(opening, cx)
    }

    pub fn edit_text(
        &self,
        params: LanguageServerEditParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.edit_text(&params))
    }

    pub fn text_saved(
        &self,
        path: PathBuf,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.text_saved(&path))
    }

    pub fn close_text(
        &self,
        path: PathBuf,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.close_text(&path))
    }

    pub fn find_places(
        &self,
        params: LanguageServerPlacesParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerPlaces, CallError>> {
        self.call(cx, move |takod| takod.find_places(&params))
    }

    pub fn find_calls(
        &self,
        params: LanguageServerCallsParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerCalls, CallError>> {
        self.call(cx, move |takod| takod.find_calls(&params))
    }

    pub fn find_colors(
        &self,
        params: LanguageServerColorsParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerColors, CallError>> {
        self.call(cx, move |takod| takod.find_colors(&params))
    }

    pub fn predict_line(
        &self,
        params: GhostPredictionAskParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<GhostPrediction, CallError>> {
        self.call(cx, move |takod| takod.predict_line(&params))
    }

    pub fn find_hints(
        &self,
        params: LanguageServerHintsParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerHints, CallError>> {
        self.call(cx, move |takod| takod.find_hints(&params))
    }

    pub fn hover(
        &self,
        params: LanguageServerHoverParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerHover, CallError>> {
        self.call(cx, move |takod| takod.hover(&params))
    }

    pub fn same_symbol(
        &self,
        params: LanguageServerSameSymbolParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerSameSymbol, CallError>> {
        self.call(cx, move |takod| takod.same_symbol(&params))
    }

    pub fn file_symbols(
        &self,
        params: LanguageServerSymbolsParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerSymbols, CallError>> {
        self.call(cx, move |takod| takod.file_symbols(&params))
    }

    pub fn find_symbols(
        &self,
        params: LanguageServerFindSymbolsParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerFoundSymbols, CallError>> {
        self.call(cx, move |takod| takod.find_symbols(&params))
    }

    pub fn complete(
        &self,
        params: LanguageServerCompleteParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerCompletion, CallError>> {
        self.call(cx, move |takod| takod.complete(&params))
    }

    pub fn completion_docs(
        &self,
        params: LanguageServerCompletionDocsParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerCompletionDocs, CallError>> {
        self.call(cx, move |takod| takod.completion_docs(&params))
    }

    pub fn signature(
        &self,
        params: LanguageServerSignatureParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerSignature, CallError>> {
        self.call(cx, move |takod| takod.signature(&params))
    }

    pub fn language_server_choices(
        &self,
        params: LanguageServerChoicesParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerChoices, CallError>> {
        self.call(cx, move |takod| takod.language_server_choices(&params))
    }

    pub fn choose_language_server(
        &mut self,
        params: LanguageServerChooseParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<ServerKey, CallError>> {
        let choosing = self.call(cx, move |takod| takod.choose_language_server(&params));
        self.note_the_server(choosing, cx)
    }

    pub fn find_fixes(
        &self,
        params: LanguageServerFixesParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerFixes, CallError>> {
        self.call(cx, move |takod| takod.find_fixes(&params))
    }

    pub fn can_rename(
        &self,
        params: LanguageServerCanRenameParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<LanguageServerCanRename, CallError>> {
        self.call(cx, move |takod| takod.can_rename(&params))
    }

    pub fn make_edits(
        &self,
        params: LanguageServerMakeEditsParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<EditSet, CallError>> {
        self.call(cx, move |takod| takod.make_edits(&params))
    }

    pub fn start_language_server(
        &mut self,
        key: ServerKey,
        cx: &mut Context<Connection>,
    ) -> Task<Result<ServerKey, CallError>> {
        let params = LanguageServerStartParams {
            worktree: key.worktree,
            language: key.language,
        };
        let starting = self.call(cx, move |takod| takod.start_language_server(&params));
        self.note_the_server(starting, cx)
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::language_server::ServerState;

    use super::*;

    fn server(state: ServerState) -> LanguageServer {
        LanguageServer {
            worktree: PathBuf::from("/work/api"),
            language: Language::Rust,
            program: "rust-analyzer".to_string(),
            state,
            reason: None,
            file: None,
            install: None,
            repo_code: false,
        }
    }

    fn shown(servers: &LanguageServers) -> Option<ServerState> {
        let key = ServerKey::of(&server(ServerState::Ask));
        servers.get(&key).map(|server| server.state)
    }

    #[test]
    fn an_answer_older_than_a_change_is_dropped() {
        let mut servers = LanguageServers::default();
        let asked = servers.asked_now();
        servers.changed(server(ServerState::Running));
        servers.answered(server(ServerState::Starting), asked);
        assert_eq!(shown(&servers), Some(ServerState::Running));
    }

    #[test]
    fn an_answer_replaces_what_was_known_before_you_asked() {
        let mut servers = LanguageServers::default();
        servers.changed(server(ServerState::Stopped));
        let asked = servers.asked_now();
        servers.answered(server(ServerState::Ask), asked);
        assert_eq!(shown(&servers), Some(ServerState::Ask));
    }
}
