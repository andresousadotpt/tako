use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::bot::{BotId, Face};
use tako_protocol::notifier::About;

use super::face;
use crate::bots::found::{self, Found};
use crate::bots::memory::Memory;
use crate::bots::{changed, line, run, webhooks};
use crate::daemon::Daemon;
use crate::definition_methods::remove_own_file;
use crate::definitions::bot::BOTS;
use crate::session_delete;
use crate::session_methods::in_background;
use crate::timer::Kind;
use crate::trust_methods;

pub async fn delete(daemon: &Arc<Daemon>, bot: &BotId) -> Result<(), RpcError> {
    let found = found::one(daemon, bot).await?;
    let turning = (Arc::clone(daemon), found.clone());
    in_background(move || turning.1.turn(&turning.0, false)).await??;
    if daemon.working_bot_run(bot).is_some() {
        run::stop(daemon, bot).await?;
    }
    for run in daemon.runs_of_bot(bot) {
        session_delete::delete_with_its_work(daemon, &run.run).await?;
    }
    let deleting = Arc::clone(daemon);
    in_background(move || delete_its_files(&deleting, &found)).await??;
    daemon.notifications().clear(&About::Bot(bot.clone()));
    changed(daemon);
    Ok(())
}

fn delete_its_files(daemon: &Daemon, found: &Found) -> Result<(), RpcError> {
    let repo = found.id.repo.as_ref();
    let file = (BOTS.folder, found.path.clone());
    let own_face = its_own_face(found).map(|face| (face::IN_TAKO, face));
    for (folder, path) in own_face.into_iter().chain([file]) {
        remove_own_file(daemon, repo, folder, &path).map_err(|error| cant(&path, &error))?;
    }
    if let Some(folder) = &found.folder {
        trust_methods::check_now(daemon, folder);
    }
    forget_its_memory(daemon, &found.id)?;
    let key = line::key_of_bot(found);
    webhooks::forget_secret(daemon, &key);
    daemon.timer().forget(Kind::Bots, &key);
    Ok(())
}

fn its_own_face(found: &Found) -> Option<std::path::PathBuf> {
    let own = face::its_own(&found.id.name);
    let bot = found.read.as_ref().ok()?;
    let path = found.path.with_file_name(&own);
    (bot.face == Face::Image(own) && path.is_file()).then_some(path)
}

fn forget_its_memory(daemon: &Daemon, bot: &BotId) -> Result<(), RpcError> {
    let _one_at_a_time = daemon.bots().changes_memory();
    let memory = Memory::of(&daemon.config().home, bot);
    let indexed = memory.every_file_in_home();
    let folder = memory.folder();
    match fs::remove_dir_all(&folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(cant(&folder, &error)),
        _ => daemon.index_now(&indexed),
    }
    Ok(())
}

fn cant(path: &Path, error: &io::Error) -> RpcError {
    let path = path.display();
    RpcError::internal(format!("tako can't delete {path}: {error}"))
}
