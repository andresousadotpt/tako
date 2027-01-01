use std::path::PathBuf;
use std::sync::Mutex;

use rusqlite::Connection;
use tako_protocol::bot::BotId;
use tako_protocol::index::{
    CodeSearchParams, CodeSearchResult, DocHit, DocsSearchParams, DocsSearchResult,
};
use tako_protocol::storage::RepoId;

use crate::index::code::{CodeIndex, CodeReader};
use crate::index::database;
use crate::index::locked;
use crate::index::search::{self, ArmDoc};
use crate::index::store::StoreError;

pub const MAX_IDLE_READERS: usize = 4;

pub struct Live {
    database: PathBuf,
    idle_readers: Mutex<Vec<Connection>>,
    code: CodeReader,
}

impl Live {
    pub fn open(database: PathBuf, code: &CodeIndex) -> Result<Live, StoreError> {
        Ok(Live {
            database,
            idle_readers: Mutex::new(Vec::new()),
            code: code.reader()?,
        })
    }

    pub fn reload_code(&self) {
        if let Err(error) = self.code.reload() {
            tracing::warn!(%error, "can't reload the code index");
        }
    }

    pub fn search_docs(&self, params: &DocsSearchParams) -> Result<DocsSearchResult, StoreError> {
        self.with_reader(|reader| search::search_docs(reader, params))
    }

    pub fn search_docs_for_an_arm(
        &self,
        params: &DocsSearchParams,
        repos: &[RepoId],
    ) -> Result<Vec<ArmDoc>, StoreError> {
        self.with_reader(|reader| search::search_docs_for_an_arm(reader, params, repos))
    }

    pub fn search_docs_of_a_bot(
        &self,
        params: &DocsSearchParams,
        bot: &BotId,
    ) -> Result<Vec<DocHit>, StoreError> {
        self.with_reader(|reader| search::search_docs_of_a_bot(reader, params, bot))
    }

    pub fn search_code(&self, params: &CodeSearchParams) -> Result<CodeSearchResult, StoreError> {
        self.with_reader(|reader| search::search_code(reader, &self.code, params))
            .map(|hits| CodeSearchResult { hits })
    }

    pub fn with_reader<T>(
        &self,
        search: impl FnOnce(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let idle = locked(&self.idle_readers).pop();
        let reader = match idle {
            Some(reader) => reader,
            None => database::open_reader(&self.database)?,
        };
        let found = search(&reader);
        let mut idle_readers = locked(&self.idle_readers);
        if idle_readers.len() < MAX_IDLE_READERS {
            idle_readers.push(reader);
        }
        found
    }
}
