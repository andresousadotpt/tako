mod answers;
mod asked_lines;
mod calls;
mod cargo_fetch;
mod cargo_folder;
pub mod check;
pub mod choices;
mod client;
mod closed_files;
mod colors;
mod completion;
mod documents;
mod edit_sets;
mod fixes;
mod format;
mod found_places;
mod hints;
mod installed;
mod list;
mod making_edits;
pub mod place;
mod pool;
mod problem_requests;
pub mod program_files;
pub mod reach;
mod renames;
mod repo_symbols;
mod requests;
mod running;
mod rust_projects;
mod same_symbol;
mod sandbox;
mod server;
mod session_servers;
mod signature;
mod start_options;
mod symbol_search;
mod symbols;
mod texts;
mod watch;
mod watched_files;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tako_protocol::RpcError;
use tako_protocol::language_server::{
    Language, LanguageServer, LanguageServerEditParams, TextPlace,
};
use tokio::sync::{mpsc, oneshot};

use self::documents::Document;
use self::place::Place;
use self::pool::{AfterCrash, Pool, ServerKey};
use self::server::{Ask, Command, Server};
use self::texts::{OpenText, Texts};
use crate::clients::ConnectionId;
use crate::daemon::Daemon;

pub use self::calls::FoundCalls;
pub use self::cargo_folder::{CARGO_FOLDERS, remove_unused as remove_unused_cargo_folders};
pub use self::found_places::FoundPlaces;
pub use self::server::{Answer, Question};
pub use self::symbol_search::{NewestSymbolSearch, SymbolSearch};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    pub unused: Duration,
    pub without_an_app: Duration,
    pub answer: Duration,
    pub version: Duration,
    pub fetch: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            unused: Duration::from_secs(10 * 60),
            without_an_app: Duration::from_secs(30),
            answer: Duration::from_secs(10),
            version: Duration::from_secs(10),
            fetch: Duration::from_secs(5 * 60),
        }
    }
}

struct Handle {
    commands: mpsc::UnboundedSender<Command>,
    shown: LanguageServer,
}

#[derive(Default)]
struct State {
    pool: Pool,
    servers: BTreeMap<ServerKey, Handle>,
    texts: Texts,
    held: HashSet<PathBuf>,
}

impl State {
    fn use_server(&mut self, key: &ServerKey, command: Command) {
        self.pool.used(key, Instant::now());
        self.send(key, command);
    }

    fn send(&self, key: &ServerKey, command: Command) {
        if let Some(handle) = self.servers.get(key) {
            let _ = handle.commands.send(command);
        }
    }

    fn stop(&self, keys: &[ServerKey]) -> Vec<oneshot::Receiver<()>> {
        keys.iter()
            .map(|key| {
                let (gone, is_gone) = oneshot::channel();
                self.send(key, Command::Stop { gone });
                is_gone
            })
            .collect()
    }
}

pub struct NewText {
    pub path: PathBuf,
    pub file: PathBuf,
    pub connection: ConnectionId,
    pub version: i32,
    pub text: String,
}

pub struct Asked {
    pub version: i32,
    key: ServerKey,
    answer: oneshot::Receiver<Result<Answer, RpcError>>,
}

pub type StateLater = oneshot::Receiver<LanguageServer>;

#[derive(Default)]
pub struct LanguageServers {
    state: Mutex<State>,
}

impl LanguageServers {
    pub fn open(
        &self,
        daemon: &Arc<Daemon>,
        place: Place,
        language: Language,
        new: NewText,
    ) -> StateLater {
        let key = self.server_for(daemon, &place, language);
        let (reply, shown) = oneshot::channel();
        let mut state = self.state();
        if state
            .texts
            .get(&new.file)
            .is_some_and(|text| text.key != key)
        {
            state.close(&new.file);
        }
        state.texts.open(
            &key,
            &new.file,
            new.path,
            new.connection,
            Document::new(new.version, new.text),
        );
        let file = new.file;
        state.use_server(&key, Command::Open { place, file, reply });
        shown
    }

    pub fn edit(&self, params: &LanguageServerEditParams) -> Result<(), RpcError> {
        let mut state = self.state();
        let (file, text) = state.texts.at(&params.path)?;
        let (document, changes) = text
            .document
            .edited(params.version, &params.edits)
            .map_err(|bad| RpcError::invalid_params(bad.field()))?;
        text.document = document;
        let (key, file, opening) = (text.key.clone(), file.clone(), text.opening);
        let edit = Command::Edit {
            file,
            opening,
            version: params.version,
            changes,
        };
        state.use_server(&key, edit);
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<(), RpcError> {
        let mut state = self.state();
        let (file, text) = state.texts.at(path)?;
        let (key, file) = (text.key.clone(), file.clone());
        state.use_server(&key, Command::Save { file });
        Ok(())
    }

    pub fn close(&self, path: &Path) -> Result<(), RpcError> {
        let mut state = self.state();
        let (file, _) = state.texts.at(path)?;
        let file = file.clone();
        state.close(&file);
        Ok(())
    }

    pub fn ask(
        &self,
        path: &Path,
        version: i32,
        at: TextPlace,
        question: Question,
    ) -> Result<Asked, RpcError> {
        let mut state = self.state();
        let (file, text) = state.texts.at(path)?;
        if text.document.version != version {
            return Err(RpcError::invalid_params("version"));
        }
        let (reply, answer) = oneshot::channel();
        let key = text.key.clone();
        let ask = Ask {
            file: file.clone(),
            opening: text.opening,
            document: text.document.clone(),
            at,
            question,
            reply,
        };
        state.use_server(&key, Command::Ask(ask));
        Ok(Asked {
            version,
            key,
            answer,
        })
    }

    pub async fn answer(&self, asked: Asked, limit: Duration) -> Result<Answer, RpcError> {
        match tokio::time::timeout(limit, asked.answer).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) | Err(_) => Err(self.not_ready(&asked.key)),
        }
    }

    fn not_ready(&self, key: &ServerKey) -> RpcError {
        let state = self.state();
        match state.servers.get(key) {
            Some(handle) => RpcError::language_server_not_ready(&handle.shown),
            None => RpcError::not_found("language server", &key.folder.display().to_string()),
        }
    }

    pub fn check(&self, daemon: &Arc<Daemon>, place: &Place, language: Language) -> StateLater {
        let asking = self.server_for(daemon, place, language);
        let (reply, shown) = oneshot::channel();
        let mut reply = Some(reply);
        for (key, handle) in &self.state().servers {
            let reply = (*key == asking).then(|| reply.take()).flatten();
            let _ = handle.commands.send(Command::Check { reply });
        }
        shown
    }

    pub fn check_all(&self) {
        let state = self.state();
        for handle in state.servers.values() {
            let _ = handle.commands.send(Command::Check { reply: None });
        }
    }

    pub fn try_again(&self, worktree: &Path, language: Language) -> Result<StateLater, RpcError> {
        let mut state = self.state();
        let key = state
            .servers
            .iter()
            .find(|(key, handle)| key.language == language && handle.shown.worktree == worktree)
            .map(|(key, _)| key.clone())
            .ok_or_else(|| {
                RpcError::not_found("language server", &worktree.display().to_string())
            })?;
        let (reply, shown) = oneshot::channel();
        state.pool.forget_crashes(&key);
        state.use_server(&key, Command::TryAgain { reply });
        Ok(shown)
    }

    fn server_for(&self, daemon: &Arc<Daemon>, place: &Place, language: Language) -> ServerKey {
        let key = ServerKey {
            folder: place.real_folder.clone(),
            language,
        };
        self.state().servers.entry(key.clone()).or_insert_with(|| {
            let shown = server::not_asked_yet(place, language);
            Handle {
                commands: Server::start(daemon, key.clone(), place.clone(), shown.clone()),
                shown,
            }
        });
        key
    }

    pub async fn stop_all(&self) {
        let gone = {
            let state = self.state();
            let keys: Vec<ServerKey> = state.servers.keys().cloned().collect();
            state.stop(&keys)
        };
        futures::future::join_all(gone).await;
    }

    pub async fn hold(&self, folders: &[PathBuf]) {
        let gone = {
            let mut state = self.state();
            state.held.extend(folders.iter().cloned());
            let keys = state.servers_in(folders);
            state.stop(&keys)
        };
        futures::future::join_all(gone).await;
    }

    pub fn release(&self, folders: &[PathBuf]) {
        let mut state = self.state();
        for folder in folders {
            state.held.remove(folder);
        }
    }

    pub fn forget(&self, folders: &[PathBuf]) {
        self.release(folders);
        let mut state = self.state();
        for key in state.servers_in(folders) {
            state.texts.forget_server(&key);
            state.servers.remove(&key);
            state.pool.forget_crashes(&key);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.state().servers.is_empty()
    }

    pub fn close_texts_of(&self, connection: ConnectionId) {
        let mut state = self.state();
        for file in state.texts.of_connection(connection) {
            state.close(&file);
        }
    }

    fn is_held(&self, key: &ServerKey) -> bool {
        self.state().held.contains(&key.folder)
    }

    fn admit(&self, key: &ServerKey) -> Option<oneshot::Receiver<()>> {
        let mut state = self.state();
        let one_too_many = state.pool.admit(key, Instant::now())?;
        state.stop(&[one_too_many]).pop()
    }

    fn left(&self, key: &ServerKey) {
        self.state().pool.left(key);
    }

    fn crashed(&self, key: &ServerKey) -> AfterCrash {
        let mut state = self.state();
        state.pool.left(key);
        state.pool.crashed(key, Instant::now())
    }

    fn unused_since(&self, key: &ServerKey) -> Option<Instant> {
        self.state().pool.unused_since(key)
    }

    fn show(&self, key: &ServerKey, shown: &LanguageServer) -> bool {
        let mut state = self.state();
        let Some(handle) = state.servers.get_mut(key) else {
            return false;
        };
        let is_new = handle.shown != *shown;
        handle.shown = shown.clone();
        is_new
    }

    fn texts_of(&self, key: &ServerKey) -> Vec<(PathBuf, OpenText)> {
        self.state().texts.of_server(key)
    }

    pub fn open_files(&self, folder: &Path, language: Language) -> Vec<PathBuf> {
        let key = ServerKey {
            folder: folder.to_path_buf(),
            language,
        };
        let texts = self.texts_of(&key);
        texts.into_iter().map(|(file, _)| file).collect()
    }

    fn open_texts(&self, key: &ServerKey) -> Vec<(PathBuf, OpenText)> {
        self.state().texts.of_server(key)
    }

    fn text(&self, file: &Path) -> Option<OpenText> {
        self.state().texts.get(file).cloned()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn servers_in(&self, folders: &[PathBuf]) -> Vec<ServerKey> {
        self.servers
            .keys()
            .filter(|key| folders.contains(&key.folder))
            .cloned()
            .collect()
    }

    fn close(&mut self, file: &Path) {
        if let Some(closed) = self.texts.close(file) {
            let file = file.to_path_buf();
            self.use_server(&closed.key, Command::Close { file });
        }
    }
}
