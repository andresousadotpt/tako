use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use futures::future::join_all;
use lsp_types::request::WorkspaceSymbolRequest;
use lsp_types::{WorkspaceSymbolParams, WorkspaceSymbolResponse};
use tako_protocol::RpcError;
use tako_protocol::language_server::{LanguageServerFoundSymbols, SearchedServer, ServerState};
use tokio::sync::oneshot;
use tokio::time::timeout;

use super::client::Client;
use super::place::places;
use super::repo_symbols::{AnswerOf, ServerSymbol, best_symbols, symbols_in};
use super::running::{OpenFiles, blocking};
use super::server::Command;
use super::session_servers::{SessionServer, one_for_each_repo};
use super::{LanguageServers, ServerKey};
use crate::daemon::Daemon;
use crate::sessions::file::SessionFile;

const A_NEWER_SEARCH: &str = "A newer search for symbols took its place.";

#[derive(Default)]
pub struct NewestSymbolSearch {
    is_wanted: Option<oneshot::Sender<()>>,
}

pub struct SymbolSearch {
    query: String,
    servers: Vec<SessionServer>,
    replaced: oneshot::Receiver<()>,
}

enum Answered {
    NotAsked,
    Symbols(Vec<ServerSymbol>),
    NoAnswer,
}

impl NewestSymbolSearch {
    fn replace(&mut self) -> oneshot::Receiver<()> {
        let (is_wanted, replaced) = oneshot::channel();
        self.is_wanted = Some(is_wanted);
        replaced
    }
}

impl LanguageServers {
    pub fn search_symbols(
        &self,
        newest: &mut NewestSymbolSearch,
        session: &SessionFile,
        home: &Path,
        query: String,
    ) -> SymbolSearch {
        let shown = |key: &ServerKey| Some(self.state().servers.get(key)?.shown.clone());
        SymbolSearch {
            query,
            servers: one_for_each_repo(places(session, home), shown),
            replaced: newest.replace(),
        }
    }

    async fn running_client(&self, key: &ServerKey) -> Option<Client> {
        let (reply, client) = oneshot::channel();
        self.state().send(key, Command::LendClient { reply });
        client.await.ok()
    }
}

impl SymbolSearch {
    pub async fn run(
        self,
        daemon: Arc<Daemon>,
        limit: Duration,
    ) -> Result<LanguageServerFoundSymbols, RpcError> {
        tokio::select! {
            found = find(daemon, self.query, self.servers, limit) => found,
            _ = self.replaced => Err(RpcError::internal(A_NEWER_SEARCH)),
        }
    }
}

async fn find(
    daemon: Arc<Daemon>,
    query: String,
    servers: Vec<SessionServer>,
    limit: Duration,
) -> Result<LanguageServerFoundSymbols, RpcError> {
    let has_a_query = !query.trim().is_empty();
    let asking = servers.into_iter().map(|server| async {
        let is_asked = has_a_query && server.shown.state == ServerState::Running;
        let answered = if is_asked {
            ask(&daemon, &server.key, &query, limit).await
        } else {
            Answered::NotAsked
        };
        (server, answered)
    });
    let mut searched = Vec::new();
    let mut answers = Vec::new();
    for (server, answered) in join_all(asking).await {
        searched.push(SearchedServer {
            folder: server.place.trusted_as.clone(),
            repo: server.place.repo.clone(),
            server: server.shown,
            no_answer: matches!(answered, Answered::NoAnswer),
        });
        if let Answered::Symbols(symbols) = answered {
            answers.push(AnswerOf {
                language: server.key.language,
                files: OpenFiles {
                    daemon: Arc::clone(&daemon),
                    place: server.place.clone(),
                },
                place: server.place,
                symbols,
            });
        }
    }
    let symbols = blocking(move || best_symbols(&query, &answers)).await?;
    Ok(LanguageServerFoundSymbols {
        symbols,
        servers: searched,
    })
}

async fn ask(daemon: &Daemon, key: &ServerKey, query: &str, limit: Duration) -> Answered {
    let asking = async {
        let client = daemon.language_servers().running_client(key).await?;
        request(&client, query).await
    };
    match timeout(limit, asking).await {
        Ok(Some(found)) => Answered::Symbols(symbols_in(found)),
        Ok(None) | Err(_) => Answered::NoAnswer,
    }
}

async fn request(client: &Client, query: &str) -> Option<Option<WorkspaceSymbolResponse>> {
    let params = WorkspaceSymbolParams {
        query: query.split_whitespace().collect(),
        ..WorkspaceSymbolParams::default()
    };
    let answer = client.request::<WorkspaceSymbolRequest>(params).await;
    answer
        .inspect_err(|error| tracing::info!(%error, "a language server found no symbols"))
        .ok()
}
