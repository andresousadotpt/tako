use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use async_lsp::router::Router;
use async_lsp::{AnyNotification, AnyRequest, ErrorCode, MainLoop, ResponseError, ServerSocket};
use lsp_types::notification::{
    DidChangeConfiguration, DidChangeTextDocument, DidChangeWatchedFiles, DidCloseTextDocument,
    DidOpenTextDocument, DidSaveTextDocument, Exit, Initialized, Notification, PublishDiagnostics,
};
use lsp_types::request::{
    InlayHintRefreshRequest, RegisterCapability, Request, SemanticTokensRefresh, Shutdown,
    UnregisterCapability,
};
use lsp_types::{
    DidChangeConfigurationParams, DidChangeTextDocumentParams, DidChangeWatchedFilesParams,
    DidCloseTextDocumentParams, DidOpenTextDocumentParams, DidSaveTextDocumentParams,
    FileChangeType, InitializedParams, PublishDiagnosticsParams, SemanticTokensLegend,
    TextDocumentContentChangeEvent, TextDocumentIdentifier, TextDocumentItem, Url,
    VersionedTextDocumentIdentifier,
};
use serde_json::Value;
use tako_protocol::language_server::Language;
use tokio::sync::mpsc;
use tokio::time::timeout;

use super::closed_files::ClosedFile;
use super::documents::Document;
use super::sandbox::SandboxedPlan;
use super::start_options;
use super::watched_files::WatchedFiles;
use crate::acp::process::{self, AgentProcess};

pub const INITIALIZE_LIMIT: Duration = Duration::from_secs(60);
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(2);
const SERVER_STATUS: &str = "experimental/serverStatus";
const CONFIGURATION: &str = "workspace/configuration";
const RUST_ANALYZER: &str = "rust-analyzer";
const NEW_PROGRESS: &str = "window/workDoneProgress/create";

enum Initialize {}

impl Request for Initialize {
    type Params = Value;
    type Result = Value;
    const METHOD: &'static str = "initialize";
}

enum ReadTheRepoAgain {}

impl Request for ReadTheRepoAgain {
    type Params = ();
    type Result = Value;
    const METHOD: &'static str = "rust-analyzer/reloadWorkspace";
}

#[derive(Debug)]
pub enum Event {
    Initialized,
    HasReadTheRepo,
    Problems(PublishDiagnosticsParams),
    ProblemsInAClosedFile(ClosedFile),
    HintsChanged,
    ColorsChanged,
    Ended,
}

pub struct Start<'a> {
    pub language: Language,
    pub repo_code: bool,
    pub plan: &'a SandboxedPlan,
    pub linked_projects: &'a [PathBuf],
}

#[derive(Clone)]
pub struct Client {
    socket: ServerSocket,
    process: AgentProcess,
    watched_files: Arc<Mutex<WatchedFiles>>,
    settings: Arc<Mutex<Value>>,
    language: Language,
    repo_code: bool,
    takes_saves: bool,
    color_legend: Arc<OnceLock<SemanticTokensLegend>>,
}

struct FromServer {
    folder: PathBuf,
    events: mpsc::UnboundedSender<Event>,
    watched_files: Arc<Mutex<WatchedFiles>>,
    settings: Arc<Mutex<Value>>,
}

impl Client {
    pub fn start(start: &Start<'_>, events: mpsc::UnboundedSender<Event>) -> io::Result<Client> {
        let (language, repo_code, root) = (start.language, start.repo_code, &start.plan.root);
        let settings = start_options::settings(language, repo_code, start.linked_projects);
        let params = start_options::initialize_params(language, root, repo_code, &settings)
            .ok_or_else(|| io::Error::other("the folder's path isn't absolute"))?;
        let piped = process::spawn_piped(&start.plan.plan, root)?;
        let settings = Arc::new(Mutex::new(settings));
        let watched_files = Arc::new(Mutex::new(WatchedFiles::default()));
        let from_server = FromServer {
            folder: root.clone(),
            events: events.clone(),
            watched_files: Arc::clone(&watched_files),
            settings: Arc::clone(&settings),
        };
        let (main_loop, socket) = MainLoop::new_client(|_| router(from_server));
        let client = Client {
            socket,
            process: piped.process,
            watched_files,
            settings,
            language,
            repo_code,
            takes_saves: start_options::takes_saves(language, repo_code),
            color_legend: Arc::default(),
        };
        let messages = tokio::spawn(main_loop.run_buffered(piped.stdout, piped.stdin));
        let (process, ended) = (client.process.clone(), events.clone());
        let own_folder = Arc::clone(&start.plan.own_folder);
        tokio::spawn(async move {
            tokio::select! {
                result = messages => tracing::info!(?result, "a language server's messages ended"),
                () = process.exited() => {}
            }
            let _ = ended.send(Event::Ended);
            process.gone().await;
            tokio::task::spawn_blocking(move || drop(own_folder));
        });
        tokio::spawn(client.clone().initialize(params, events));
        Ok(client)
    }

    pub fn color_legend(&self) -> Option<SemanticTokensLegend> {
        self.color_legend.get().cloned()
    }

    async fn initialize(self, params: Value, events: mpsc::UnboundedSender<Event>) {
        let answer = timeout(INITIALIZE_LIMIT, self.socket.request::<Initialize>(params)).await;
        let event = match answer {
            Ok(Ok(answer)) => {
                if let Some(legend) = legend_in(&answer) {
                    let _ = self.color_legend.set(legend);
                }
                self.notify::<Initialized>(InitializedParams {});
                Event::Initialized
            }
            failed => {
                tracing::warn!(?failed, "a language server didn't start");
                Event::Ended
            }
        };
        let _ = events.send(event);
    }

    pub fn link(&self, projects: &[PathBuf]) {
        *locked(&self.settings) = start_options::settings(self.language, self.repo_code, projects);
        self.notify::<DidChangeConfiguration>(DidChangeConfigurationParams {
            settings: Value::Null,
        });
    }

    pub fn open(&self, path: &Path, document: &Document) {
        let Some(uri) = url(path) else {
            return;
        };
        self.notify::<DidOpenTextDocument>(DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri,
                language_id: language_id(self.language, path).to_string(),
                version: document.version,
                text: document.text.to_string(),
            },
        });
    }

    pub fn change(&self, path: &Path, version: i32, changes: Vec<TextDocumentContentChangeEvent>) {
        let Some(uri) = url(path) else {
            return;
        };
        self.notify::<DidChangeTextDocument>(DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier { uri, version },
            content_changes: changes,
        });
    }

    pub fn save(&self, path: &Path) {
        let Some(uri) = url(path).filter(|_| self.takes_saves) else {
            return;
        };
        self.notify::<DidSaveTextDocument>(DidSaveTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
            text: None,
        });
    }

    pub fn close(&self, path: &Path) {
        let Some(uri) = url(path) else {
            return;
        };
        self.notify::<DidCloseTextDocument>(DidCloseTextDocumentParams {
            text_document: TextDocumentIdentifier { uri },
        });
    }

    pub fn files_changed(&self, changes: &[(PathBuf, FileChangeType)]) {
        let changes = locked(&self.watched_files).events(changes);
        if !changes.is_empty() {
            self.notify::<DidChangeWatchedFiles>(DidChangeWatchedFilesParams { changes });
        }
    }

    pub async fn read_the_repo_again(&self) {
        if let Err(error) = self.request::<ReadTheRepoAgain>(()).await {
            tracing::info!(%error, "a language server didn't read the repo again");
        }
    }

    pub async fn request<R: Request>(&self, params: R::Params) -> async_lsp::Result<R::Result> {
        self.socket.request::<R>(params).await
    }

    fn notify<N: Notification>(&self, params: N::Params) {
        if let Err(error) = self.socket.notify::<N>(params) {
            tracing::debug!(%error, "a language server is gone");
        }
    }

    pub async fn stop(&self) {
        let asked = timeout(SHUTDOWN_LIMIT, self.socket.request::<Shutdown>(())).await;
        if asked.is_ok() {
            self.notify::<Exit>(());
        }
        self.process.stop().await;
    }

    pub fn last_error_line(&self, known_values: &[String]) -> Option<String> {
        self.process
            .last_stderr_lines(known_values)
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(str::to_string)
    }
}

pub fn url(path: &Path) -> Option<Url> {
    Url::from_file_path(path).ok()
}

fn language_id(language: Language, path: &Path) -> &'static str {
    let extension = path.extension().and_then(|extension| extension.to_str());
    match (language, extension) {
        (Language::Rust, _) => "rust",
        (Language::Typescript, Some("tsx")) => "typescriptreact",
        (Language::Typescript, Some("jsx")) => "javascriptreact",
        (Language::Typescript, Some("js" | "mjs" | "cjs")) => "javascript",
        (Language::Typescript, _) => "typescript",
    }
}

fn router(from_server: FromServer) -> Router<FromServer> {
    let mut router = Router::new(from_server);
    router
        .unhandled_notification(|from_server, notification| {
            from_server.note(notification);
            ControlFlow::Continue(())
        })
        .unhandled_request(|from_server, request| std::future::ready(from_server.answer(request)));
    router
}

impl FromServer {
    fn note(&self, notification: AnyNotification) {
        let event = match notification.method.as_str() {
            PublishDiagnostics::METHOD => serde_json::from_value(notification.params)
                .inspect_err(|error| tracing::warn!(%error, "can't read a server's problems"))
                .map(Event::Problems)
                .ok(),
            SERVER_STATUS if notification.params["quiescent"] == true => {
                Some(Event::HasReadTheRepo)
            }
            _ => None,
        };
        if let Some(event) = event {
            let _ = self.events.send(event);
        }
    }

    fn answer(&self, request: AnyRequest) -> Result<Value, ResponseError> {
        match request.method.as_str() {
            CONFIGURATION => Ok(configurations(&request.params, &locked(&self.settings))),
            RegisterCapability::METHOD => {
                let params = params(request.params)?;
                locked(&self.watched_files).register(&self.folder, params);
                Ok(Value::Null)
            }
            UnregisterCapability::METHOD => {
                locked(&self.watched_files).unregister(&params(request.params)?);
                Ok(Value::Null)
            }
            InlayHintRefreshRequest::METHOD => {
                let _ = self.events.send(Event::HintsChanged);
                Ok(Value::Null)
            }
            SemanticTokensRefresh::METHOD => {
                let _ = self.events.send(Event::ColorsChanged);
                Ok(Value::Null)
            }
            NEW_PROGRESS => Ok(Value::Null),
            method => Err(ResponseError::new(
                ErrorCode::METHOD_NOT_FOUND,
                format!("tako has no {method}"),
            )),
        }
    }
}

fn legend_in(answer: &Value) -> Option<SemanticTokensLegend> {
    let provider = &answer["capabilities"]["semanticTokensProvider"];
    let takes_a_range = provider["range"] == true || provider["range"].is_object();
    let legend = takes_a_range.then(|| provider["legend"].clone())?;
    serde_json::from_value(legend).ok()
}

fn configurations(params: &Value, settings: &Value) -> Value {
    let items = params["items"].as_array().cloned().unwrap_or_default();
    items
        .iter()
        .map(|item| match item["section"].as_str() {
            Some(RUST_ANALYZER) => settings.clone(),
            section => start_options::configuration(section),
        })
        .collect()
}

fn params<T: serde::de::DeserializeOwned>(params: Value) -> Result<T, ResponseError> {
    serde_json::from_value(params)
        .map_err(|error| ResponseError::new(ErrorCode::INVALID_PARAMS, error))
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_file_has_its_language_id() {
        let id = |language, name: &str| language_id(language, Path::new(name));
        assert_eq!(id(Language::Rust, "a.rs"), "rust");
        for (name, expected) in [
            ("a.ts", "typescript"),
            ("a.mts", "typescript"),
            ("a.tsx", "typescriptreact"),
            ("a.jsx", "javascriptreact"),
            ("a.cjs", "javascript"),
        ] {
            assert_eq!(id(Language::Typescript, name), expected);
        }
    }

    #[test]
    fn every_asked_setting_gets_an_answer_in_order() {
        let asked = serde_json::json!({ "items": [{ "section": "editor" }, { "section": "js/ts" }, { "section": "rust-analyzer" }] });
        let settings = serde_json::json!({ "linkedProjects": ["/repos/course/a.rs"] });
        let answer = configurations(&asked, &settings);
        assert_eq!(answer[0], Value::Null);
        assert!(answer[1].is_object());
        assert_eq!(answer[2], settings);
    }
}
