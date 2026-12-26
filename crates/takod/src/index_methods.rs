use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::index::{
    CodeSearchParams, CodeSearchResult, DocsSearchParams, DocsSearchResult, IndexStatusResult,
};
use tako_protocol::types::Empty;

use crate::daemon::Daemon;
use crate::index::{Job, KNOWLEDGE_LIBRARY_KEY, StoreError, best_line};
use crate::params::field;

impl Daemon {
    pub fn index_status(&self) -> IndexStatusResult {
        self.storage().index().status()
    }

    pub fn rebuild_index(&self) -> Empty {
        self.storage().index().rebuild();
        Empty {}
    }

    pub fn link_knowledge_library(&self) {
        let values = self.settings().values;
        let folders = values
            .get(KNOWLEDGE_LIBRARY_KEY)
            .and_then(Value::as_array)
            .map(|folders| {
                folders
                    .iter()
                    .filter_map(Value::as_str)
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default();
        self.storage().index().send(Job::Library(folders));
    }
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
    };
    run_blocking(move || {
        let mut found = daemon.storage().index().search_code(&params)?;
        best_line::fill(&params.query, &mut found.hits, &daemon.secret_values());
        Ok(found)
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
