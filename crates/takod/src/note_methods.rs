use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::learner::Area;
use tako_protocol::note::{Note, NoteId, NoteListFiltersResult, NoteListParams, NoteListResult};

use crate::daemon::Daemon;
use crate::index::StoreError;
use crate::learner::concepts::Concepts;
use crate::notes::id;
use crate::params::field;

const NOTE: &str = "note";

pub async fn list(daemon: Arc<Daemon>, params: Option<Value>) -> Result<NoteListResult, RpcError> {
    let params = params.as_ref();
    let params = NoteListParams {
        query: field::<Option<_>>(params, "query")?.unwrap_or_default(),
        by: field(params, "by")?,
        repo: field(params, "repo")?,
        area: field(params, "area")?,
        offset: field::<Option<_>>(params, "offset")?.unwrap_or_default(),
        limit: field(params, "limit")?,
    };
    read(move || {
        let concepts = match params.area {
            Some(Area::Concept { .. }) => Concepts::read_or_none(&daemon.config().home),
            Some(Area::Code { .. }) | None => Concepts::default(),
        };
        daemon.storage().index().list_notes(&params, &concepts)
    })
    .await
}

pub async fn get(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Note, RpcError> {
    let note: NoteId = field(params.as_ref(), NOTE)?;
    let path = id::path_in_home(&note).ok_or_else(|| RpcError::invalid_params(NOTE))?;
    read(move || daemon.storage().index().get_note(&path))
        .await?
        .ok_or_else(|| RpcError::not_found(NOTE, &note.0))
}

pub async fn list_filters(daemon: Arc<Daemon>) -> Result<NoteListFiltersResult, RpcError> {
    read(move || {
        let concepts = Concepts::read_or_none(&daemon.config().home);
        daemon.storage().index().list_note_filters(&concepts)
    })
    .await
}

async fn read<T: Send + 'static>(
    from_the_index: impl FnOnce() -> Result<T, StoreError> + Send + 'static,
) -> Result<T, RpcError> {
    match tokio::task::spawn_blocking(from_the_index).await {
        Ok(read) => read.map_err(|error| RpcError::internal(error.to_string())),
        Err(error) => Err(RpcError::internal(error.to_string())),
    }
}
