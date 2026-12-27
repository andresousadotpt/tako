use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_file::{LoopFile, LoopFileContent, LoopList};
use tako_protocol::types::Empty;
use tako_protocol::{RpcError, method};

use crate::arm_file_methods::read_definitions;
use crate::daemon::Daemon;
use crate::definitions::{Places, shipped_loops};
use crate::loops::start;
use crate::params::field;

pub async fn list(daemon: Arc<Daemon>, params: Option<Value>) -> Result<LoopList, RpcError> {
    let folders: Vec<PathBuf> = field(params.as_ref(), "folders")?;
    let loops = read_definitions(&daemon, folders.clone(), Places::read_loops).await?;
    let runs_by_default = start::runs_by_default(&daemon, folders).await?;
    let shipped = shipped_loops().into_iter().map(|shipped| LoopFile {
        name: shipped.name,
        place: DefinitionPlace::Shipped,
        content: LoopFileContent::Loop(shipped.fields),
    });
    let others = loops.listed().map(|(place, file)| LoopFile {
        name: file.name,
        place,
        content: match file.read {
            Ok(read) => LoopFileContent::Loop(read.fields),
            Err(error) => LoopFileContent::Error(error),
        },
    });
    Ok(LoopList {
        files: shipped.chain(others).collect(),
        runs_by_default,
    })
}

pub fn notify_changed(daemon: &Daemon) {
    daemon.notify_apps(method::LOOP_CHANGED, Empty {});
}
