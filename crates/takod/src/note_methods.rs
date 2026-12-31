use std::path::Path;
use std::sync::Arc;
use std::{fs, io};

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::learner::Area;
use tako_protocol::note::{
    DeletedNote, Note, NoteFindLinksResult, NoteId, NoteLinkParams, NoteListFiltersResult,
    NoteListParams, NoteListResult, NoteSaveAnswerParams, WrittenBy,
};
use tako_protocol::storage::RepoId;
use tako_redact::redact;
use time::OffsetDateTime;

use crate::daemon::Daemon;
use crate::index::{Job, StoreError};
use crate::learner::concepts::Concepts;
use crate::notes::file::MAX_NOTE_BYTES;
use crate::notes::links::{self, CantLink};
use crate::notes::{self, NewNote, answer, id, row, trash};
use crate::numbered_file;
use crate::params::field;

const NOTE: &str = "note";
const TEXT: &str = "text";
const REPO: &str = "repo";
const DELETED: &str = "deleted";

pub async fn list(daemon: Arc<Daemon>, params: Option<Value>) -> Result<NoteListResult, RpcError> {
    let params = params.as_ref();
    let params = NoteListParams {
        query: field::<Option<_>>(params, "query")?.unwrap_or_default(),
        by: field(params, "by")?,
        about: field(params, "about")?,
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

pub async fn create(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Note, RpcError> {
    let text: String = field(params.as_ref(), TEXT)?;
    let repo: Option<RepoId> = field(params.as_ref(), REPO)?;
    if text.trim().is_empty() || text.len() > MAX_NOTE_BYTES {
        return Err(RpcError::invalid_params(TEXT));
    }
    change(move || {
        let home = &daemon.config().home;
        let note = NewNote {
            by: WrittenBy::You,
            name: None,
            repo: repo.as_ref(),
            session: None,
            text: &text,
        };
        let words = numbered_file::name_from(&redact(&text, &daemon.secret_values()));
        let path =
            notes::save_as(home, &words, &note, OffsetDateTime::now_utc()).map_err(failed)?;
        row_of(&daemon, &path)
    })
    .await
}

pub async fn find_links(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<NoteFindLinksResult, RpcError> {
    let params = params.as_ref();
    let query = field::<Option<String>>(params, "query")?.unwrap_or_default();
    let repo: Option<RepoId> = field(params, REPO)?;
    let repos = daemon.list_repos().repos;
    let mut found = NoteFindLinksResult::default();
    match repo {
        None => {
            let every_repo = repos.into_iter().map(|listed| listed.repo).collect();
            found.repos = links::find_repos(&query, every_repo);
        }
        Some(repo) => {
            let own = repos.into_iter().find(|listed| listed.repo == repo);
            for folder in own.iter().flat_map(|listed| &listed.folders) {
                if let Ok(files) = daemon.file_lists().files(folder).await {
                    found.code = links::find_code(&query, &files.paths);
                    break;
                }
            }
        }
    }
    found.concepts = change(move || {
        let concepts = Concepts::read_or_none(&daemon.config().home);
        Ok(links::find_concepts(&query, &concepts))
    })
    .await?;
    Ok(found)
}

pub async fn link(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Note, RpcError> {
    let params = params.as_ref();
    let params = NoteLinkParams {
        note: field(params, NOTE)?,
        version: field(params, "version")?,
        links: field(params, "links")?,
    };
    change(move || {
        let home = &daemon.config().home;
        let NoteLinkParams {
            note,
            version,
            links,
        } = &params;
        links::set(home, note, version, links).map_err(|error| match error {
            CantLink::NoNote => RpcError::not_found(NOTE, &note.0),
            CantLink::WrongLinks => RpcError::invalid_params("links"),
            CantLink::Failed(why) => RpcError::internal(why),
            CantLink::FileChanged | CantLink::BrokenFields(_) => {
                RpcError::invalid_request(error.to_string())
            }
        })?;
        let path = id::path_in_home(note).ok_or_else(|| RpcError::invalid_params(NOTE))?;
        index_now(&daemon, &path);
        row::of(home, &path).map_err(failed)
    })
    .await
}

pub async fn delete(daemon: Arc<Daemon>, params: Option<Value>) -> Result<DeletedNote, RpcError> {
    let note: NoteId = field(params.as_ref(), NOTE)?;
    change(move || {
        let home = &daemon.config().home;
        let today = OffsetDateTime::now_utc().date();
        let deleted = trash::delete(home, &note, today).map_err(|error| gone(error, &note.0))?;
        if let Some(path) = id::path_in_home(&note) {
            index_now(&daemon, &path);
        }
        if let Err(error) = trash::remove_old(home, today) {
            tracing::warn!(%error, "can't remove old deleted notes");
        }
        Ok(deleted)
    })
    .await
}

pub async fn restore(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Note, RpcError> {
    let deleted: String = field(params.as_ref(), DELETED)?;
    change(move || {
        let home = &daemon.config().home;
        let deleted = DeletedNote { deleted };
        let path = trash::restore(home, &deleted).map_err(|error| gone(error, &deleted.deleted))?;
        index_now(&daemon, &path);
        row::of(home, &path).map_err(failed)
    })
    .await
}

pub async fn save_answer(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Note, RpcError> {
    let params = params.as_ref();
    let params = NoteSaveAnswerParams {
        session: field(params, "session")?,
        arm: field(params, "arm")?,
    };
    change(move || {
        let path = answer::save_the_last(&daemon, &params)?;
        row_of(&daemon, &path)
    })
    .await
}

fn index_now(daemon: &Daemon, path_in_home: &str) {
    if let Ok(home) = fs::canonicalize(&daemon.config().home) {
        let changed = Job::Changed(vec![home.join(path_in_home)]);
        daemon.storage().index().send(changed);
    }
}

fn row_of(daemon: &Daemon, path: &Path) -> Result<Note, RpcError> {
    let home = &daemon.config().home;
    let path_in_home = path.strip_prefix(home).ok().and_then(Path::to_str);
    let path_in_home = path_in_home.ok_or_else(|| RpcError::internal("the note has no path"))?;
    index_now(daemon, path_in_home);
    row::of(home, path_in_home).map_err(failed)
}

fn failed(error: io::Error) -> RpcError {
    RpcError::internal(error.to_string())
}

fn gone(error: io::Error, note: &str) -> RpcError {
    match error.kind() {
        io::ErrorKind::NotFound => RpcError::not_found(NOTE, note),
        _ => failed(error),
    }
}

async fn change<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, RpcError> + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(RpcError::internal(error.to_string())))
}

async fn read<T: Send + 'static>(
    from_the_index: impl FnOnce() -> Result<T, StoreError> + Send + 'static,
) -> Result<T, RpcError> {
    change(move || from_the_index().map_err(|error| RpcError::internal(error.to_string()))).await
}
