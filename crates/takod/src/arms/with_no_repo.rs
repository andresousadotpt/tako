use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::arm::ArmId;
use tako_protocol::model::ModelSource;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::place::Place;
use super::runner::ArmSpec;
use super::workplace::Workplace;
use crate::arm_methods::{self, Placement};
use crate::daemon::Daemon;
use crate::model_settings::{self, Levels, Resolved};

const EMPTY_FOLDER: &str = "empty";

pub struct Helper {
    pub name: &'static str,
    pub session: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YourAgent {
    name: String,
    model: Option<Resolved>,
}

impl YourAgent {
    pub fn of(daemon: &Daemon) -> Option<YourAgent> {
        let yours = model_settings::your_default(daemon);
        match yours.as_ref().and_then(|yours| yours.agent.clone()) {
            Some(name) => {
                let levels = Levels::default().with(ModelSource::You, yours);
                Some(YourAgent {
                    name,
                    model: levels.resolve(),
                })
            }
            None => daemon.newest_arm().map(|arm| YourAgent {
                name: arm.agent,
                model: arm.model,
            }),
        }
    }
}

impl Helper {
    pub async fn spec(&self, daemon: &Arc<Daemon>, agent: YourAgent) -> Result<ArmSpec, String> {
        let YourAgent { name, model } = agent;
        let plan = arm_methods::plan(daemon, &name).await;
        let plan = plan.map_err(|error| error.message)?;
        let placement = Placement {
            repo: RepoId(self.name.to_string()),
            workplace: Workplace::Join(Place::YourFolder {
                your_folder: self.empty_folder(&daemon.config().arm_temp),
            }),
            other_folders: Vec::new(),
        };
        let session = SessionId(self.session.to_string());
        let id = ArmId(self.name.to_string());
        Ok(arm_methods::read_only_spec(
            daemon, &session, &id, &name, placement, plan, model,
        ))
    }

    fn empty_folder(&self, arm_temp: &Path) -> PathBuf {
        arm_temp.join(self.name).join(EMPTY_FOLDER)
    }
}
