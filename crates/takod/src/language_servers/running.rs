use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lsp_types::request::{
    DocumentHighlightRequest, DocumentSymbolRequest, GotoDeclaration, GotoDefinition,
    GotoImplementation, GotoTypeDefinition, HoverRequest, References, Request as ServerRequest,
};
use lsp_types::{
    DocumentHighlightParams, DocumentSymbolParams, FileChangeType, GotoDefinitionParams,
    GotoDefinitionResponse, HoverParams, Location, ReferenceContext, ReferenceParams,
    TextDocumentContentChangeEvent, TextDocumentIdentifier, TextDocumentPositionParams,
};
use tako_protocol::RpcError;
use tako_protocol::language_server::{FileSymbol, Language, PlaceKind, TextPlace, TextSpan};
use tokio::sync::{mpsc, oneshot};

use super::answers;
use super::client::{Client, Event, url};
use super::closed_files::ClosedFiles;
use super::documents::{Document, to_position};
use super::found_places::{Files, FoundPlaces, found_places, locations, without};
use super::place::Place;
use super::pool::ServerKey;
use super::problem_requests::ProblemRequests;
use super::requests::Requests;
use super::same_symbol::same_symbol;
use super::start_options;
use super::symbols::file_symbols;
use super::texts::OpenText;
use crate::daemon::Daemon;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Question {
    Places(PlaceKind),
    Hover,
    SameSymbol,
    Symbols,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Places(FoundPlaces),
    Hover(Option<String>),
    SameSymbol(Vec<TextSpan>),
    Symbols(Vec<FileSymbol>),
}

pub struct Ask {
    pub file: PathBuf,
    pub opening: u64,
    pub document: Document,
    pub at: TextPlace,
    pub question: Question,
    pub reply: oneshot::Sender<Result<Answer, RpcError>>,
}

impl Ask {
    pub fn is_newer_than(&self, older: &Ask) -> bool {
        self.file == older.file && self.question == older.question
    }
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
    closed_files: Option<ClosedFiles>,
    requests: Requests,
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
            .then(|| ProblemRequests::new(client.clone(), found_problems.clone()));
        let closed_files = start_options::checks_the_whole_repo(language, repo_code)
            .then(|| ClosedFiles::new(found_problems));
        Running {
            client,
            repo_code,
            is_ready: false,
            events,
            is_initialized: false,
            has_read_the_repo: language == Language::Typescript,
            opened: HashMap::new(),
            problem_requests,
            closed_files,
            requests: Requests::default(),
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

    pub fn closed_files(&self) -> Option<&ClosedFiles> {
        self.closed_files.as_ref()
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
            self.requests.close(file);
            self.client.close(file);
        }
    }

    pub fn has(&self, file: &Path, version: i32) -> bool {
        self.opened
            .get(file)
            .is_some_and(|opened| opened.version == version)
    }

    pub fn ask(&mut self, daemon: &Arc<Daemon>, place: &Place, key: &ServerKey, ask: Ask) {
        let asked_version = Opened {
            opening: ask.opening,
            version: ask.document.version,
        };
        if self.opened.get(&ask.file) != Some(&asked_version) {
            let _ = ask.reply.send(Err(RpcError::invalid_params("version")));
            return;
        }
        let request = Request {
            language: key.language,
            daemon: Arc::clone(daemon),
            client: self.client.clone(),
            place: place.clone(),
        };
        let (daemon, key) = (Arc::clone(daemon), key.clone());
        let (file, question) = (ask.file.clone(), ask.question);
        self.requests.start(&file, question, async move {
            let answer = request.answer(&ask).await;
            let answer =
                answer.unwrap_or_else(|Gone| Err(daemon.language_servers().not_ready(&key)));
            let _ = ask.reply.send(answer);
        });
    }
}

struct Request {
    language: Language,
    daemon: Arc<Daemon>,
    client: Client,
    place: Place,
}

struct Gone;

struct OpenFiles {
    daemon: Arc<Daemon>,
    place: Place,
    asked: PathBuf,
    asked_text: Arc<str>,
}

impl Files for OpenFiles {
    fn open_text(&self, path: &Path) -> Option<Arc<str>> {
        if path == self.asked {
            return Some(Arc::clone(&self.asked_text));
        }
        let open = self.daemon.language_servers().text(path)?;
        Some(open.document.text)
    }

    fn shown_path(&self, path: &Path) -> PathBuf {
        match self.daemon.language_servers().text(path) {
            Some(open) => open.path,
            None => self.place.shown_path(path),
        }
    }
}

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
            Question::Places(kind) => self.places(kind, ask, at).await,
            Question::Hover => self.hover(at).await,
            Question::SameSymbol => self.same_symbol(ask, at).await,
            Question::Symbols => self.symbols(ask, at.text_document).await,
        }
    }

    async fn places(
        self,
        kind: PlaceKind,
        ask: &Ask,
        at: TextDocumentPositionParams,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let found = match kind {
            PlaceKind::Definition => self.go_to::<GotoDefinition>(at).await?,
            PlaceKind::Declaration => self.go_to::<GotoDeclaration>(at).await?,
            PlaceKind::TypeDefinition => self.go_to::<GotoTypeDefinition>(at).await?,
            PlaceKind::Implementation => self.go_to::<GotoImplementation>(at).await?,
            PlaceKind::Uses => self.uses(at).await?,
        };
        let files = OpenFiles {
            daemon: self.daemon,
            place: self.place,
            asked: ask.file.clone(),
            asked_text: Arc::clone(&ask.document.text),
        };
        Ok(read(move || Answer::Places(found_places(kind, found, &files))).await)
    }

    async fn go_to<R>(&self, at: TextDocumentPositionParams) -> Result<Vec<Location>, Gone>
    where
        R: ServerRequest<Params = GotoDefinitionParams, Result = Option<GotoDefinitionResponse>>,
    {
        let params = GotoDefinitionParams {
            text_document_position_params: at,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        or_nothing(self.client.request::<R>(params).await).map(locations)
    }

    async fn uses(&self, at: TextDocumentPositionParams) -> Result<Vec<Location>, Gone> {
        let definitions = self.go_to::<GotoDefinition>(at.clone()).await?;
        let can_leave_out_the_definition = !definitions.is_empty();
        let params = ReferenceParams {
            text_document_position: at,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
            context: ReferenceContext {
                include_declaration: can_leave_out_the_definition,
            },
        };
        let uses = or_nothing(self.client.request::<References>(params).await)?;
        Ok(without(uses.unwrap_or_default(), &definitions))
    }

    async fn hover(self, at: TextDocumentPositionParams) -> Result<Result<Answer, RpcError>, Gone> {
        let params = HoverParams {
            text_document_position_params: at,
            work_done_progress_params: Default::default(),
        };
        let found = or_nothing(self.client.request::<HoverRequest>(params).await)?;
        Ok(Ok(Answer::Hover(answers::hover_text(found))))
    }

    async fn same_symbol(
        self,
        ask: &Ask,
        at: TextDocumentPositionParams,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let params = DocumentHighlightParams {
            text_document_position_params: at,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let found = or_nothing(
            self.client
                .request::<DocumentHighlightRequest>(params)
                .await,
        )?;
        let (text, at) = (Arc::clone(&ask.document.text), ask.at);
        Ok(
            read(move || Answer::SameSymbol(same_symbol(found.unwrap_or_default(), at, &text)))
                .await,
        )
    }

    async fn symbols(
        self,
        ask: &Ask,
        text_document: TextDocumentIdentifier,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let params = DocumentSymbolParams {
            text_document,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        let found = or_nothing(self.client.request::<DocumentSymbolRequest>(params).await)?;
        let (text, language) = (Arc::clone(&ask.document.text), self.language);
        Ok(read(move || Answer::Symbols(file_symbols(language, found, &text))).await)
    }
}

async fn read(answer: impl FnOnce() -> Answer + Send + 'static) -> Result<Answer, RpcError> {
    tokio::task::spawn_blocking(answer)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))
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
