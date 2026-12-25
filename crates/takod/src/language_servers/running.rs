use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::future::join_all;
use lsp_types::request::{
    Completion, DocumentHighlightRequest, DocumentSymbolRequest, GotoDeclaration, GotoDefinition,
    GotoImplementation, GotoTypeDefinition, HoverRequest, References, Request as ServerRequest,
    ResolveCompletionItem, SignatureHelpRequest,
};
use lsp_types::{
    CompletionParams, CompletionResponse, DocumentHighlightParams, DocumentSymbolParams,
    FileChangeType, GotoDefinitionParams, GotoDefinitionResponse, HoverParams, Location,
    ReferenceContext, ReferenceParams, SignatureHelpParams, TextDocumentContentChangeEvent,
    TextDocumentIdentifier, TextDocumentPositionParams,
};
use tako_protocol::RpcError;
use tako_protocol::language_server::{
    CallDirection, CallsOf, ColoredName, CompletionAsked, CompletionRow, CompletionRowDocs,
    EditAction, EditSet, FileSymbol, Fix, Hint, Language, LineRange, PlaceKind, Signature,
    TextPlace, TextSpan,
};
use tokio::sync::{mpsc, oneshot};

use super::answers;
use super::calls::{FoundCalls, KeptCalls};
use super::cargo_fetch::CargoFetch;
use super::client::{Client, Event, Start, url};
use super::closed_files::ClosedFiles;
use super::completion::{Kept, KeptCompletion, ShownRow, Word, context, row_docs};
use super::documents::{Document, to_position};
use super::fixes::KeptFixes;
use super::format;
use super::found_places::{Files, FoundPlaces, found_places, locations, without};
use super::place::Place;
use super::pool::ServerKey;
use super::problem_requests::ProblemRequests;
use super::requests::Requests;
use super::rust_projects::RustProjects;
use super::same_symbol::same_symbol;
use super::sandbox::SandboxedPlan;
use super::signature::signature;
use super::start_options;
use super::symbols::file_symbols;
use super::texts::OpenText;
use crate::daemon::Daemon;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Question {
    Places(PlaceKind),
    Hover,
    SameSymbol,
    Symbols,
    Complete(CompletionAsked),
    CompletionDocs,
    Signature,
    Fixes(TextSpan),
    CanRename,
    MakeEdits(EditAction),
    Calls {
        of: CallsOf,
        direction: CallDirection,
    },
    Hints(LineRange),
    Colors(LineRange),
}

impl Question {
    pub fn replaces(&self, older: &Question) -> bool {
        self.family() == older.family()
    }

    pub fn family(&self) -> Question {
        match self {
            Question::Complete(_) => Question::Complete(CompletionAsked::Typing),
            Question::Fixes(_) => Question::Fixes(TextSpan::default()),
            Question::MakeEdits(_) => Question::MakeEdits(EditAction::OrganizeImports),
            Question::Calls { of, .. } => Question::Calls {
                of: match of {
                    CallsOf::At(_) => CallsOf::At(TextPlace::default()),
                    CallsOf::Call(id) => CallsOf::Call(*id),
                },
                direction: CallDirection::default(),
            },
            Question::Hints(_) => Question::Hints(LineRange::default()),
            Question::Colors(_) => Question::Colors(LineRange::default()),
            question => question.clone(),
        }
    }

    pub fn may_run_a_program(&self, language: Language) -> bool {
        let is_format = matches!(self, Question::MakeEdits(EditAction::Format { .. }));
        is_format && format::runs_a_program(language)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Places(FoundPlaces),
    Hover(Option<String>),
    SameSymbol(Vec<TextSpan>),
    Symbols(Vec<FileSymbol>),
    Completion(Vec<CompletionRow>),
    CompletionDocs(Vec<CompletionRowDocs>),
    Signature(Option<Signature>),
    Fixes(Vec<Fix>),
    CanRename(TextSpan),
    EditSet(EditSet),
    Calls(FoundCalls),
    Hints(Vec<Hint>),
    Colors(Vec<ColoredName>),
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
        self.file == older.file && self.question.replaces(&older.question)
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
    pub shows_hints: bool,
    pub shows_colors: bool,
    events: mpsc::UnboundedReceiver<Event>,
    is_initialized: bool,
    has_read_the_repo: bool,
    opened: HashMap<PathBuf, Opened>,
    problem_requests: Option<ProblemRequests>,
    closed_files: Option<ClosedFiles>,
    completion: KeptCompletion,
    fixes: KeptFixes,
    calls: KeptCalls,
    requests: Requests,
    fetch: Option<Arc<CargoFetch>>,
    projects: Option<RustProjects>,
    files_on_their_own: Vec<PathBuf>,
}

impl Running {
    pub fn start(
        language: Language,
        repo_code: bool,
        plan: &SandboxedPlan,
        open_files: Vec<PathBuf>,
    ) -> io::Result<Running> {
        let (found_problems, events) = mpsc::unbounded_channel();
        let (projects, mut files_on_their_own) = (plan.projects.clone(), open_files);
        files_on_their_own.retain(|file| {
            let projects = projects.as_ref();
            projects.is_some_and(|projects| projects.is_on_its_own(file))
        });
        let linked_projects = projects
            .as_ref()
            .map(|projects| projects.linked_with(&files_on_their_own))
            .unwrap_or_default();
        let start = Start {
            language,
            repo_code,
            plan,
            linked_projects: &linked_projects,
        };
        let client = Client::start(&start, found_problems.clone())?;
        let problem_requests = start_options::sends_problems_only_when_asked(language)
            .then(|| ProblemRequests::new(client.clone(), found_problems.clone()));
        let closed_files = start_options::checks_the_whole_repo(language, repo_code)
            .then(|| ClosedFiles::new(found_problems));
        Ok(Running {
            client,
            repo_code,
            is_ready: false,
            shows_hints: false,
            shows_colors: false,
            events,
            is_initialized: false,
            has_read_the_repo: language == Language::Typescript,
            opened: HashMap::new(),
            problem_requests,
            closed_files,
            completion: KeptCompletion::default(),
            fixes: KeptFixes::default(),
            calls: KeptCalls::default(),
            requests: Requests::default(),
            fetch: plan.fetch.clone(),
            projects,
            files_on_their_own,
        })
    }

    pub fn has_other_projects_now(&self) -> bool {
        self.projects
            .as_ref()
            .is_some_and(|projects| projects.have_changed(&self.files_on_their_own))
    }

    pub fn lacks_the_project_of(&self, file: &Path) -> bool {
        self.projects
            .as_ref()
            .is_some_and(|projects| projects.lack_the_one_of(file))
    }

    fn link_if_on_its_own(&mut self, file: &Path) {
        let Some(projects) = &self.projects else {
            return;
        };
        let is_known = self.files_on_their_own.iter().any(|known| known == file);
        if is_known || !projects.is_on_its_own(file) {
            return;
        }
        self.files_on_their_own.push(file.to_path_buf());
        self.client
            .link(&projects.linked_with(&self.files_on_their_own));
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
        self.link_if_on_its_own(file);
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

    pub fn libraries_changed(&self, files: BTreeSet<PathBuf>) {
        let Some(fetch) = self.fetch.clone() else {
            return;
        };
        let client = self.client.clone();
        tokio::spawn(async move {
            if fetch.run_if_changed(files).await {
                client.read_the_repo_again().await;
            }
        });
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
            self.fixes.close(file);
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
        self.shows_hints |= matches!(ask.question, Question::Hints(_));
        self.shows_colors |= matches!(ask.question, Question::Colors(_));
        let request = Request {
            language: key.language,
            key: key.clone(),
            daemon: Arc::clone(daemon),
            client: self.client.clone(),
            place: place.clone(),
            completion: self.completion.clone(),
            fixes: self.fixes.clone(),
            calls: self.calls.clone(),
        };
        let (daemon, key) = (Arc::clone(daemon), key.clone());
        let (file, question) = (ask.file.clone(), ask.question.clone());
        self.requests.start(&file, &question, async move {
            let answer = request.answer(&ask).await;
            let answer =
                answer.unwrap_or_else(|Gone| Err(daemon.language_servers().not_ready(&key)));
            let _ = ask.reply.send(answer);
        });
    }
}

pub(super) struct Request {
    pub language: Language,
    pub key: ServerKey,
    pub daemon: Arc<Daemon>,
    pub client: Client,
    pub place: Place,
    pub fixes: KeptFixes,
    pub calls: KeptCalls,
    completion: KeptCompletion,
}

pub(super) struct Gone;

pub struct OpenFiles {
    pub daemon: Arc<Daemon>,
    pub place: Place,
}

pub(super) struct AskedFile {
    path: PathBuf,
    text: Arc<str>,
    others: OpenFiles,
}

impl Files for OpenFiles {
    fn open_text(&self, path: &Path) -> Option<Arc<str>> {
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

impl Files for AskedFile {
    fn open_text(&self, path: &Path) -> Option<Arc<str>> {
        if path == self.path {
            return Some(Arc::clone(&self.text));
        }
        self.others.open_text(path)
    }

    fn shown_path(&self, path: &Path) -> PathBuf {
        self.others.shown_path(path)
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
        match ask.question.clone() {
            Question::Places(kind) => self.places(kind, ask, at).await,
            Question::Hover => self.hover(at).await,
            Question::SameSymbol => self.same_symbol(ask, at).await,
            Question::Symbols => self.symbols(ask, at.text_document).await,
            Question::Complete(asked) => self.complete(asked, ask, at).await,
            Question::CompletionDocs => self.completion_docs(ask).await,
            Question::Signature => self.signature(at).await,
            Question::Fixes(span) => self.fixes(span, ask, at.text_document).await,
            Question::CanRename => self.can_rename(ask, at).await,
            Question::MakeEdits(action) => self.make_edits(action, ask, at.text_document).await,
            Question::Calls { of, direction } => self.calls(of, direction, ask, at).await,
            Question::Hints(lines) => self.hints(lines, ask, at.text_document).await,
            Question::Colors(lines) => self.colors(lines, ask, at.text_document).await,
        }
    }

    pub(super) fn files(&self, ask: &Ask) -> AskedFile {
        AskedFile {
            path: ask.file.clone(),
            text: Arc::clone(&ask.document.text),
            others: OpenFiles {
                daemon: Arc::clone(&self.daemon),
                place: self.place.clone(),
            },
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
        let files = self.files(ask);
        Ok(read(move || Answer::Places(found_places(kind, found, &files))).await)
    }

    pub(super) async fn go_to<R>(
        &self,
        at: TextDocumentPositionParams,
    ) -> Result<Vec<Location>, Gone>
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

    async fn complete(
        self,
        asked: CompletionAsked,
        ask: &Ask,
        at: TextDocumentPositionParams,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let word = Word::new(Arc::clone(&ask.document.text), ask.at);
        let kept = self.completion.take().filter(|kept| {
            asked == CompletionAsked::Typing && kept.answers(&ask.file, ask.opening, &word)
        });
        let version = ask.document.version;
        let listed = match kept {
            Some(mut kept) => blocking(move || (kept.rows(version, &word), kept)).await,
            None => {
                let answer = self.ask_for_names(asked, &word, at).await?;
                let (file, opening) = (ask.file.clone(), ask.opening);
                blocking(move || {
                    let mut kept = Kept::new(file, opening, word.clone(), answer);
                    (kept.rows(version, &word), kept)
                })
                .await
            }
        };
        Ok(listed.map(|(rows, kept)| {
            self.completion.keep(kept);
            Answer::Completion(rows)
        }))
    }

    async fn ask_for_names(
        &self,
        asked: CompletionAsked,
        word: &Word,
        at: TextDocumentPositionParams,
    ) -> Result<Option<CompletionResponse>, Gone> {
        let params = CompletionParams {
            text_document_position: at,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
            context: Some(context(self.language, asked, word.before_the_caret())),
        };
        or_nothing(self.client.request::<Completion>(params).await)
    }

    async fn completion_docs(self, ask: &Ask) -> Result<Result<Answer, RpcError>, Gone> {
        let version = ask.document.version;
        let shown = self.completion.shown(&ask.file, version);
        let rows = join_all(shown.into_iter().map(|row| self.docs_of(row))).await;
        self.completion
            .keep_docs(&ask.file, version, rows.iter().cloned());
        let docs = rows.into_iter().map(|(_, docs)| docs).collect();
        Ok(Ok(Answer::CompletionDocs(docs)))
    }

    async fn docs_of(&self, row: ShownRow) -> (usize, CompletionRowDocs) {
        let ShownRow {
            index,
            item,
            needs_import,
            word,
            docs,
        } = row;
        if let Some(docs) = docs {
            return (index, docs);
        }
        let asks_for_the_import = needs_import && item.additional_text_edits.is_none();
        let asks = asks_for_the_import || start_options::sends_docs_only_when_asked(self.language);
        let item = if asks {
            let answer = self.client.request::<ResolveCompletionItem>(item).await;
            answer.unwrap_or_default()
        } else {
            item
        };
        (index, row_docs(self.language, &item, needs_import, &word))
    }

    async fn signature(
        self,
        at: TextDocumentPositionParams,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let params = SignatureHelpParams {
            context: None,
            text_document_position_params: at,
            work_done_progress_params: Default::default(),
        };
        let found = or_nothing(self.client.request::<SignatureHelpRequest>(params).await)?;
        Ok(Ok(Answer::Signature(signature(found))))
    }
}

async fn read(answer: impl FnOnce() -> Answer + Send + 'static) -> Result<Answer, RpcError> {
    blocking(answer).await
}

pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))
}

pub fn or_nothing<T>(answer: async_lsp::Result<Option<T>>) -> Result<Option<T>, Gone> {
    Ok(or_error(answer)?.unwrap_or_default())
}

pub fn or_error<T>(answer: async_lsp::Result<T>) -> Result<Result<T, RpcError>, Gone> {
    match answer {
        Ok(found) => Ok(Ok(found)),
        Err(async_lsp::Error::ServiceStopped) => Err(Gone),
        Err(error) => {
            tracing::info!(%error, "a language server has no answer");
            Ok(Err(RpcError::internal(
                "The language server has no answer.",
            )))
        }
    }
}
