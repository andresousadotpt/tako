use std::path::PathBuf;
use std::sync::{Arc, Weak};

use serde_json::Value;
use tako_protocol::file::{MAX_FOUND_LINES, TextFound, TextSearchId};
use tako_protocol::types::SessionId;
use tako_protocol::{Notification, RpcError, code, method};
use tako_search::text::TextQuery;

use crate::clients::{self, Outbox};
use crate::daemon::Daemon;
use crate::files::text_search::{SearchedFolder, TextSearch, Told};
use crate::index::walk::IgnoreRules;
use crate::params::field;

#[derive(Default)]
pub struct TextSearches {
    newest: u64,
    wanted: Option<Arc<()>>,
}

pub struct AskedSearch {
    id: TextSearchId,
    query: TextQuery,
    folders: Vec<SearchedFolder>,
    skip: Vec<PathBuf>,
    most: usize,
    wanted: Weak<()>,
}

pub struct ReadySearch {
    pub id: TextSearchId,
    search: Option<TextSearch>,
    wanted: Weak<()>,
}

impl TextSearches {
    pub fn next(
        &mut self,
        daemon: &Daemon,
        params: Option<&Value>,
    ) -> Result<AskedSearch, RpcError> {
        self.wanted = None;
        let session: SessionId = field(params, "session")?;
        let query = TextQuery {
            text: field(params, "query")?,
            match_case: field(params, "case")?,
            whole_word: field(params, "word")?,
            is_pattern: field(params, "pattern")?,
        };
        let skip = field(params, "skip")?;
        let limit: Option<usize> = field(params, "limit")?;
        let session = daemon.session_file(&session)?;
        let folders = session.folders.iter().map(|folder| SearchedFolder {
            folder: folder.clone(),
            repo: session.newest_repo_of(folder).cloned(),
            rules: IgnoreRules::of(&daemon.config().home, folder),
        });
        let wanted = Arc::new(());
        self.newest += 1;
        let asked = AskedSearch {
            id: TextSearchId(self.newest),
            query,
            folders: folders.collect(),
            skip,
            most: limit.unwrap_or(MAX_FOUND_LINES).min(MAX_FOUND_LINES),
            wanted: Arc::downgrade(&wanted),
        };
        self.wanted = Some(wanted);
        Ok(asked)
    }
}

impl AskedSearch {
    pub fn compile(self) -> Result<ReadySearch, RpcError> {
        let pattern = self
            .query
            .compile()
            .map_err(|wrong| RpcError::new(code::INVALID_PARAMS, wrong.to_string()))?;
        let has_text = !self.query.text.is_empty();
        let search = has_text.then(|| TextSearch {
            pattern,
            folders: self.folders,
            skip: self.skip.into_iter().collect(),
            most: self.most,
        });
        Ok(ReadySearch {
            id: self.id,
            search,
            wanted: self.wanted,
        })
    }
}

impl ReadySearch {
    pub fn run(self, outbox: &Outbox) {
        let Some(search) = self.search else {
            return;
        };
        let is_wanted = || self.wanted.strong_count() > 0;
        search.run(is_wanted, |told| send(outbox, self.id, told));
    }
}

fn send(outbox: &Outbox, search: TextSearchId, told: Told) {
    let found = TextFound {
        search,
        files: told.files,
        searching: told.searching,
        failed: told.failed,
        cut_short: told.cut_short,
        done: told.done,
    };
    match serde_json::to_value(found) {
        Ok(params) => clients::send(
            outbox,
            &Notification::new(method::FILE_TEXT_FOUND, Some(params)),
        ),
        Err(error) => tracing::error!(%error, "can't send the lines of a text search"),
    }
}
