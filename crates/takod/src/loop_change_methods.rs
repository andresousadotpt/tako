use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::{fs, io};

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::definition::{DefinitionKind, DefinitionPlace};
use tako_protocol::loop_change::{EntryLines, LoopEdit, LoopText};
use tako_protocol::loop_file::LoopFileContent;

use crate::arm_file_methods::read_definitions;
use crate::daemon::Daemon;
use crate::definition_methods::{invalid, trust_own_file};
use crate::definitions::loop_file::LOOPS;
use crate::definitions::loop_file::edit::{self, CantChange};
use crate::definitions::{Folder, Places, shipped_file, shipped_loops};
use crate::params::field;
use crate::rules::write::RepoEdit;
use crate::trust::digest::bytes_hash;
use crate::{atomic, loop_methods, trust_methods};

static ONE_CHANGE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub async fn read(daemon: Arc<Daemon>, params: Option<Value>) -> Result<LoopText, RpcError> {
    let params = params.as_ref();
    read_loop(&daemon, field(params, "name")?, field(params, "place")?).await
}

pub async fn change(daemon: Arc<Daemon>, params: Option<Value>) -> Result<LoopText, RpcError> {
    let params = params.as_ref();
    let name: String = field(params, "name")?;
    let place: DefinitionPlace = field(params, "place")?;
    let hash: String = field(params, "hash")?;
    let edit: LoopEdit = field(params, "edit")?;
    let seen = read_loop(&daemon, name.clone(), place.clone()).await?;
    let path = seen
        .path
        .ok_or_else(|| invalid("place", "tako ships this loop. Change a copy.".to_string()))?;
    let (writer, folder) = (Arc::clone(&daemon), folder_of(&place));
    tokio::task::spawn_blocking(move || {
        write(&writer, folder.as_deref(), &path, &hash, &edit)?;
        if let Some(folder) = &folder {
            trust_methods::check_now(&writer, folder);
        }
        Ok::<(), RpcError>(())
    })
    .await
    .map_err(|error| RpcError::internal(error.to_string()))??;
    loop_methods::notify_changed(&daemon);
    read_loop(&daemon, name, place).await
}

async fn read_loop(
    daemon: &Arc<Daemon>,
    name: String,
    place: DefinitionPlace,
) -> Result<LoopText, RpcError> {
    let missing = RpcError::not_found("loop", &name);
    let folders = folder_of(&place).into_iter().collect();
    read_definitions(daemon, folders, move |home, trusted| {
        find(&name, &place, home, trusted)
    })
    .await?
    .ok_or(missing)
}

fn folder_of(place: &DefinitionPlace) -> Option<PathBuf> {
    match place {
        DefinitionPlace::Repo { folder, .. } => Some(folder.clone()),
        DefinitionPlace::Shipped | DefinitionPlace::Yours { .. } => None,
    }
}

fn find(name: &str, place: &DefinitionPlace, home: &Path, trusted: &[Folder]) -> Option<LoopText> {
    if *place == DefinitionPlace::Shipped {
        let (_, text) = shipped_file(DefinitionKind::Loop, name)?;
        let shipped = shipped_loops().into_iter().find(|own| own.name == name)?;
        let content = LoopFileContent::Loop(shipped.fields);
        return Some(loop_text(None, text.to_string(), content));
    }
    let (_, file) = Places::read_loops(home, trusted)
        .listed()
        .find(|(listed, file)| listed == place && file.name == name)?;
    let text = fs::read_to_string(&file.path).ok()?;
    let content = match file.read {
        Ok(read) => LoopFileContent::Loop(read.fields),
        Err(error) => LoopFileContent::Error(error),
    };
    Some(loop_text(Some(file.path), text, content))
}

fn loop_text(path: Option<PathBuf>, text: String, content: LoopFileContent) -> LoopText {
    let entry_lines = edit::first_and_last_lines(&text)
        .into_iter()
        .map(|(first, last)| EntryLines { first, last })
        .collect();
    LoopText {
        path,
        hash: bytes_hash(text.as_bytes()),
        text,
        content,
        entry_lines,
    }
}

fn write(
    daemon: &Daemon,
    folder: Option<&Path>,
    path: &Path,
    seen: &str,
    edit: &LoopEdit,
) -> Result<(), RpcError> {
    let _one = ONE_CHANGE_AT_A_TIME
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let cant_write = |error: io::Error| {
        RpcError::internal(format!("tako can't write {}: {error}", path.display()))
    };
    let before = fs::read_to_string(path).map_err(cant_write)?;
    if bytes_hash(before.as_bytes()) != seen {
        return Err(RpcError::loop_changed());
    }
    let after = match edit {
        LoopEdit::Text { text } => text.clone(),
        LoopEdit::Change { change } => edit::changed(path, &before, change).map_err(refused)?,
        LoopEdit::Changes { changes } => {
            edit::changed_in_order(path, &before, changes).map_err(refused)?
        }
    };
    if after == before {
        return Ok(());
    }
    if let Some(folder) = folder {
        let edit = RepoEdit {
            before: Some(before.into_bytes()),
            after: after.clone().into_bytes(),
        };
        trust_own_file(daemon, folder, LOOPS.folder, path, &edit)?;
    }
    atomic::replace_file(path, after.as_bytes()).map_err(cant_write)
}

fn refused(why: CantChange) -> RpcError {
    invalid(
        "edit",
        match why {
            CantChange::HasAMistake(error) => error.message,
            CantChange::NoSuchEntry => "The loop has no such stage.".to_string(),
            CantChange::ReadsBackWrong => {
                "tako can't make this change without breaking the file. Change the file by hand."
                    .to_string()
            }
        },
    )
}
