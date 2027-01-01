use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::index::{
    CodeHit, CodeSearchParams, CodeSearchResult, DocsSearchParams, DocsSearchResult, IndexProgress,
    IndexStatusResult,
};
use tako_protocol::method;
use tako_protocol::types::Empty;

use crate::daemon::Daemon;
use crate::index::{Job, KNOWLEDGE_LIBRARY_KEY, StoreError, best_line};
use crate::meaning::SEARCH_BY_MEANING_KEY;
use crate::params::field;

impl Daemon {
    pub fn index_status(&self) -> IndexStatusResult {
        let mut status = self.storage().index().status();
        for root in &mut status.roots {
            root.meaning = self.storage().meaning().status(&root.root);
        }
        status
    }

    pub fn look_at_the_index(&self) -> IndexStatusResult {
        self.storage().index().send(Job::LookForFolders);
        self.index_status()
    }

    pub fn index_now(&self, paths_in_home: &[PathBuf]) {
        if let Ok(home) = self.config().home.canonicalize() {
            let changed = paths_in_home.iter().map(|path| home.join(path));
            let changed = Job::Changed(changed.collect());
            self.storage().index().send(changed);
        }
    }

    pub fn rebuild_index(&self) -> Empty {
        self.storage().index().rebuild();
        Empty {}
    }

    pub fn link_knowledge_library(&self) {
        let settings = self.settings();
        let library = folders(&settings.values, KNOWLEDGE_LIBRARY_KEY);
        if settings.error.is_none() {
            let by_meaning = folders(&settings.values, SEARCH_BY_MEANING_KEY);
            self.storage().meaning().use_folders(&library, &by_meaning);
        }
        self.storage().index().send(Job::Library(library));
    }

    pub fn read_again(&self, params: Option<&Value>) -> Result<Empty, RpcError> {
        let root: PathBuf = field(params, "root")?;
        self.storage().meaning().read_again(&root);
        Ok(Empty {})
    }

    pub fn report_meaning(&self, root: &Path) {
        let status = self.index_status().roots;
        if let Some(status) = status.into_iter().find(|status| status.root == root) {
            let progress = IndexProgress {
                root: status.root,
                files: status.files,
                total: status.total,
                state: status.state,
                meaning: status.meaning,
            };
            self.notify_apps(method::INDEX_PROGRESS, progress);
        }
    }

    pub fn find_code(&self, params: &CodeSearchParams) -> Result<Vec<CodeHit>, StoreError> {
        let mut hits = self.storage().index().search_code(params)?.hits;
        if params.by_meaning {
            hits.extend(self.storage().meaning().find(params, &hits));
        }
        Ok(hits)
    }
}

fn folders(settings: &Value, key: &str) -> Vec<PathBuf> {
    let folders = settings.get(key).and_then(Value::as_array);
    folders
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(PathBuf::from)
        .collect()
}

pub async fn search_docs(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<DocsSearchResult, RpcError> {
    let params = read_docs_search(params.as_ref())?;
    run_blocking(move || daemon.storage().index().search_docs(&params)).await
}

pub async fn search_code(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<CodeSearchResult, RpcError> {
    let params = CodeSearchParams {
        query: field(params.as_ref(), "query")?,
        repo: field(params.as_ref(), "repo")?,
        lang: field(params.as_ref(), "lang")?,
        limit: field(params.as_ref(), "limit")?,
        by_meaning: field::<Option<_>>(params.as_ref(), "by_meaning")?.unwrap_or_default(),
    };
    run_blocking(move || {
        let mut hits = daemon.find_code(&params)?;
        best_line::fill(&params.query, &mut hits, &daemon.secret_values());
        Ok(CodeSearchResult { hits })
    })
    .await
}

fn read_docs_search(params: Option<&Value>) -> Result<DocsSearchParams, RpcError> {
    Ok(DocsSearchParams {
        query: field(params, "query")?,
        kinds: field::<Option<_>>(params, "kinds")?.unwrap_or_default(),
        bot: field(params, "bot")?,
        repo: field(params, "repo")?,
        author: field(params, "author")?,
        created_from: field(params, "created_from")?,
        created_to: field(params, "created_to")?,
        limit: field(params, "limit")?,
    })
}

async fn run_blocking<T: Send + 'static>(
    search: impl FnOnce() -> Result<T, StoreError> + Send + 'static,
) -> Result<T, RpcError> {
    match tokio::task::spawn_blocking(search).await {
        Ok(Ok(found)) => Ok(found),
        Ok(Err(error)) => Err(RpcError::internal(format!("The search failed: {error}"))),
        Err(error) => Err(RpcError::internal(error.to_string())),
    }
}
