use std::collections::BTreeMap;
use std::path::Path;

use agent_client_protocol_schema::v1::{ToolCallStatus, ToolKind};
use tako_protocol::arm::ArmId;

use crate::editor::file_store::DiskFile;
use tako_app::live_sessions::{History, LiveSession};
use tako_app::transcript::{Entry, ToolEntry};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Moment {
    revisions: BTreeMap<ArmId, u64>,
}

impl Moment {
    pub fn now(live: Option<&LiveSession>) -> Moment {
        let Some(live) = live else {
            return Moment::default();
        };
        let arms = live.info().arms.iter().filter_map(|arm| {
            let loaded = live
                .arm(&arm.arm)
                .filter(|arm| arm.history() == History::Loaded)?;
            Some((arm.arm.clone(), loaded.transcript().revision()))
        });
        Moment {
            revisions: arms.collect(),
        }
    }

    pub fn who_changed_since(&self, file: &DiskFile, live: &LiveSession) -> Option<ArmId> {
        let worktree = file
            .place
            .as_ref()
            .filter(|place| place.folder.is_worktree)?;
        let changed_it = |arm: &ArmId| {
            let (Some(since), Some(live)) = (self.revisions.get(arm), live.arm(arm)) else {
                return false;
            };
            let transcript = live.transcript();
            transcript.changed_since(*since).any(|index| {
                matches!(&transcript.entries()[index], Entry::Tool(tool) if changes(tool, file))
            })
        };
        live.info()
            .arms
            .iter()
            .filter(|arm| arm.worktree == worktree.folder.path)
            .map(|arm| &arm.arm)
            .find(|arm| changed_it(arm))
            .cloned()
    }
}

fn changes(tool: &ToolEntry, file: &DiskFile) -> bool {
    let writes = matches!(
        tool.kind,
        ToolKind::Edit | ToolKind::Delete | ToolKind::Move
    );
    writes
        && tool.status != ToolCallStatus::Failed
        && tool.locations.iter().any(|at| is_at(&at.path, file))
}

fn is_at(path: &Path, file: &DiskFile) -> bool {
    file.was_asked_as(path)
        || file
            .place
            .as_ref()
            .is_some_and(|place| path == place.path || path == place.folder.path.join(&place.path))
}
