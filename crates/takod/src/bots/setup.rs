mod delete;
mod face;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::bot::BotId;
use tako_protocol::bot::setup::{
    BotAddParams, BotChange, BotPlace, BotSaveParams, BotSetFaceParams,
};
use tako_protocol::definition::NewDefinitionPlace;

use super::changed;
use super::found::{self, Found};
use crate::daemon::Daemon;
use crate::definition_methods::{self, NewFile, invalid};
use crate::definitions::bot::{self as file, BOTS, change};
use crate::definitions::new_file::FileText;
use crate::definitions::{frontmatter, name};
use crate::session_methods::in_background;
use crate::trust::digest;

pub use delete::delete;

const NO_GOAL: &str = "Write what the bot should do.";

pub async fn add(daemon: &Arc<Daemon>, new: BotAddParams) -> Result<BotId, RpcError> {
    let path = daemon.config().home.join(BOTS.folder);
    let path = path.join(format!("{}.{}", new.name, BOTS.extensions[0]));
    let file = NewFile {
        file: FileText {
            text: text_of(&daemon.config().home, &path, &new)?,
            extension: BOTS.extensions[0].to_string(),
        },
        name: new.name.clone(),
        place: match &new.place {
            BotPlace::You { .. } => NewDefinitionPlace::You,
            BotPlace::Repo { folder } => NewDefinitionPlace::Repo {
                folder: folder.clone(),
            },
        },
    };
    definition_methods::save(daemon, &BOTS, file).await?;
    let repo = match &new.place {
        BotPlace::You { .. } => None,
        BotPlace::Repo { folder } => {
            let known = daemon.trust().known(folder).and_then(|known| known.repo);
            Some(known.ok_or_else(|| RpcError::bad_folder(folder))?)
        }
    };
    let id = BotId {
        repo,
        name: new.name,
    };
    let found = found::one(daemon, &id).await?;
    let turning = Arc::clone(daemon);
    in_background(move || found.turn(&turning, true)).await??;
    changed(daemon);
    Ok(id)
}

fn text_of(home: &Path, path: &Path, new: &BotAddParams) -> Result<String, RpcError> {
    name::check(&new.name)
        .and_then(|()| name::check_is_free(&new.name, "bot"))
        .map_err(|message| invalid("name", message))?;
    if new.goal.trim().is_empty() {
        return Err(invalid("goal", NO_GOAL.to_string()));
    }
    let mut text = frontmatter::new_file(&new.name, &new.goal);
    let with = |field: &str, text: &str, change: &BotChange| {
        let changed = change::apply(text, change).map_err(RpcError::internal)?;
        file::read_as(home, None, path, &changed).map_err(|error| invalid(field, error.message))?;
        Ok::<String, RpcError>(changed)
    };
    text = with("trigger", &text, &BotChange::Trigger(new.trigger.clone()))?;
    if let BotPlace::You { repo: Some(repo) } = &new.place {
        text = with("repo", &text, &BotChange::Repos(vec![repo.clone()]))?;
    }
    Ok(text)
}

pub async fn save(daemon: &Arc<Daemon>, params: BotSaveParams) -> Result<String, RpcError> {
    let BotSaveParams { bot, hash, change } = params;
    let found = found::one(daemon, &bot).await?;
    let saving = Arc::clone(daemon);
    let saved = in_background(move || {
        let before = read_unchanged(&found, &hash)?;
        write(&saving, &found, &before, &change)
    });
    let hash = saved.await??;
    changed(daemon);
    Ok(hash)
}

pub async fn set_face(daemon: &Arc<Daemon>, params: BotSetFaceParams) -> Result<String, RpcError> {
    let BotSetFaceParams { bot, hash, png } = params;
    let png = face::read(&png).map_err(RpcError::invalid_request)?;
    let found = found::one(daemon, &bot).await?;
    let saving = Arc::clone(daemon);
    let saved = in_background(move || {
        let before = read_unchanged(&found, &hash)?;
        let face = face::write(&saving, &found, png)?;
        write(&saving, &found, &before, &BotChange::Face(face))
    });
    let hash = saved.await??;
    changed(daemon);
    Ok(hash)
}

fn read_unchanged(found: &Found, hash: &str) -> Result<String, RpcError> {
    let path = found.path.display();
    let text = fs::read_to_string(&found.path)
        .map_err(|error| RpcError::internal(format!("tako can't read {path}: {error}")))?;
    if digest::bytes_hash(text.as_bytes()) == hash {
        return Ok(text);
    }
    let file = found.path.file_name().unwrap_or_default().to_string_lossy();
    Err(RpcError::invalid_request(format!(
        "{file} changed on disk. Look at its new values, then change it again."
    )))
}

fn write(
    daemon: &Daemon,
    found: &Found,
    before: &str,
    change: &BotChange,
) -> Result<String, RpcError> {
    let after = change::apply(before, change).map_err(RpcError::invalid_request)?;
    let repo = found.folder.as_deref();
    let in_a_repo = repo.map(|folder| (folder, daemon.trust().repo_or_folder(folder)));
    file::read_as(&daemon.config().home, in_a_repo, &found.path, &after)
        .map_err(|error| RpcError::invalid_request(error.message))?;
    if after != before {
        definition_methods::save_change(daemon, &BOTS, repo, (&found.path, before), &after)?;
    }
    Ok(digest::bytes_hash(after.as_bytes()))
}
