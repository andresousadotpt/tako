use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lsp_types::request::{GotoDefinition, HoverRequest};
use lsp_types::{
    FileChangeType, GotoDefinitionParams, HoverParams, TextDocumentContentChangeEvent,
    TextDocumentIdentifier, TextDocumentPositionParams,
};
use tako_protocol::RpcError;
use tako_protocol::language_server::{FilePlace, Language, TextPlace};
use tokio::sync::{mpsc, oneshot};

use super::answers;
use super::client::{Client, Event, url};
use super::documents::{Document, to_position};
use super::place::Place;
use super::pool::ServerKey;
use super::problem_requests::ProblemRequests;
use super::start_options;
use super::texts::OpenText;
use crate::daemon::Daemon;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    Definition,
    Hover,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Places(Vec<FilePlace>),
    Hover(Option<String>),
}

pub struct Ask {
    pub file: PathBuf,
    pub opening: u64,
    pub document: Document,
    pub at: TextPlace,
    pub question: Question,
    pub reply: oneshot::Sender<Result<Answer, RpcError>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Opened {
    opening: u64,
    version: i32,
}

pub struct Running {
    pub client: Client,
    pub repo_code: bool,
    pub is_ready: bool,
    events: mpsc::UnboundedReceiver<Event>,
    is_initialized: bool,
    has_read_the_repo: bool,
    opened: HashMap<PathBuf, Opened>,
    problem_requests: Option<ProblemRequests>,
}

impl Running {
    pub fn new(
        client: Client,
        language: Language,
        repo_code: bool,
        events: mpsc::UnboundedReceiver<Event>,
        found_problems: mpsc::UnboundedSender<Event>,
    ) -> Running {
        let problem_requests = start_options::sends_problems_only_when_asked(language)
            .then(|| ProblemRequests::new(client.clone(), found_problems));
        Running {
            client,
            repo_code,
            is_ready: false,
            events,
            is_initialized: false,
            has_read_the_repo: language == Language::Typescript,
            opened: HashMap::new(),
            problem_requests,
        }
    }

    pub async fn next_event(&mut self) -> Event {
        self.events.recv().await.unwrap_or(Event::Ended)
    }

    pub fn initialized(&mut self, texts: Vec<(PathBuf, OpenText)>) {
        self.is_initialized = true;
        for (file, text) in texts {
            self.open(&file, &text);
        }
    }

    pub fn has_read_the_repo(&mut self) {
        self.has_read_the_repo = true;
    }

    pub fn becomes_ready(&mut self) -> bool {
        let becomes_ready = self.is_initialized && self.has_read_the_repo && !self.is_ready;
        self.is_ready |= becomes_ready;
        becomes_ready
    }

    pub fn open(&mut self, file: &Path, text: &OpenText) {
        if !self.is_initialized {
            return;
        }
        self.close(file);
        self.client.open(file, &text.document);
        let opened = Opened {
            opening: text.opening,
            version: text.document.version,
        };
        self.opened.insert(file.to_path_buf(), opened);
        self.ask_for_problems();
    }

    fn ask_for_problems(&mut self) {
        if let Some(requests) = &mut self.problem_requests {
            let texts = self.opened.iter();
            let texts = texts.map(|(file, opened)| (file.clone(), opened.version));
            requests.ask_soon(texts.collect());
        }
    }

    pub fn files_changed(&mut self, files: &[(PathBuf, FileChangeType)]) {
        self.client.files_changed(files);
        self.ask_for_problems();
    }

    pub fn edit(
        &mut self,
        file: &Path,
        opening: u64,
        version: i32,
        changes: Vec<TextDocumentContentChangeEvent>,
    ) {
        if let Some(opened) = self.opened.get_mut(file)
            && opened.opening == opening
            && opened.version < version
        {
            opened.version = version;
            self.client.change(file, version, changes);
            self.ask_for_problems();
        }
    }

    pub fn save(&self, file: &Path) {
        if self.opened.contains_key(file) {
            self.client.save(file);
        }
    }

    pub fn close(&mut self, file: &Path) {
        if self.opened.remove(file).is_some() {
            self.client.close(file);
        }
    }

    pub fn has(&self, file: &Path, version: i32) -> bool {
        self.opened
            .get(file)
            .is_some_and(|opened| opened.version == version)
    }

    pub fn ask(&self, daemon: &Arc<Daemon>, place: &Place, key: &ServerKey, ask: Ask) {
        let asked_version = Opened {
            opening: ask.opening,
            version: ask.document.version,
        };
        if self.opened.get(&ask.file) != Some(&asked_version) {
            let _ = ask.reply.send(Err(RpcError::invalid_params("version")));
            return;
        }
        let request = Request {
            daemon: Arc::clone(daemon),
            client: self.client.clone(),
            place: place.clone(),
        };
        let (daemon, key) = (Arc::clone(daemon), key.clone());
        tokio::spawn(async move {
            let answer = request.answer(&ask).await;
            let answer =
                answer.unwrap_or_else(|Gone| Err(daemon.language_servers().not_ready(&key)));
            let _ = ask.reply.send(answer);
        });
    }
}

struct Request {
    daemon: Arc<Daemon>,
    client: Client,
    place: Place,
}

struct Gone;

impl Request {
    async fn answer(self, ask: &Ask) -> Result<Result<Answer, RpcError>, Gone> {
        let Some(uri) = url(&ask.file) else {
            return Ok(Err(RpcError::invalid_params("path")));
        };
        let at = TextDocumentPositionParams {
            text_document: TextDocumentIdentifier { uri },
            position: to_position(&ask.document.text, ask.at),
        };
        match ask.question {
            Question::Definition => self.definition(ask, at).await,
            Question::Hover => self.hover(at).await,
        }
    }

    async fn definition(
        self,
        ask: &Ask,
        at: TextDocumentPositionParams,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let params = GotoDefinitionParams {
            text_document_position_params: at,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let found = or_nothing(self.client.request::<GotoDefinition>(params).await)?;
        let (file, text) = (ask.file.clone(), Arc::clone(&ask.document.text));
        let places = tokio::task::spawn_blocking(move || {
            let open_text = |path: &Path| {
                if path == file {
                    return Some(Arc::clone(&text));
                }
                let open = self.daemon.language_servers().text(path)?;
                Some(open.document.text)
            };
            answers::places(found, open_text, |path| self.place.shown_path(path))
        });
        Ok(places
            .await
            .map(Answer::Places)
            .map_err(|error| RpcError::internal(error.to_string())))
    }

    async fn hover(self, at: TextDocumentPositionParams) -> Result<Result<Answer, RpcError>, Gone> {
        let params = HoverParams {
            text_document_position_params: at,
            work_done_progress_params: Default::default(),
        };
        let found = or_nothing(self.client.request::<HoverRequest>(params).await)?;
        Ok(Ok(Answer::Hover(answers::hover_text(found))))
    }
}

fn or_nothing<T>(answer: async_lsp::Result<Option<T>>) -> Result<Option<T>, Gone> {
    match answer {
        Ok(found) => Ok(found),
        Err(async_lsp::Error::ServiceStopped) => Err(Gone),
        Err(error) => {
            tracing::info!(%error, "a language server has no answer");
            Ok(None)
        }
    }
}
