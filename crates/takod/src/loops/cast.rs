use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::arm_file::{ArmIsOff, ArmOffPlace};
use tako_protocol::loop_file::{LoopStage, StageRuns};
use tako_protocol::storage::{FileError, RepoId};
use tako_protocol::task::{ArmOff, Intent};
use tako_protocol::types::SessionId;

use super::changes::{self, ChangedFiles};
use super::for_task::{ForThisTask, Spot};
use super::record::{RunArm, TaskRun};
use crate::arm_file_methods::read_definitions;
use crate::arm_off_methods::arms_off;
use crate::daemon::Daemon;
use crate::definitions::arm::{ARMS, Arm};
use crate::definitions::loop_file::Loop;
use crate::definitions::{Arms, Places, shipped_loops};
use crate::session_methods::Identified;

pub struct Cast {
    repos: Vec<RepoCast>,
    changed: Option<ChangedFiles>,
    for_task: Option<ForThisTask>,
    started: Vec<Spot>,
}

struct RepoCast {
    repo: RepoId,
    arms: Arms,
    off: Vec<ArmIsOff>,
}

pub struct LeftOut {
    pub arm: Arm,
    pub repo: RepoId,
    pub off: ArmOff,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub arm: Arm,
    pub repo: RepoId,
}

impl Cast {
    pub async fn read(
        daemon: &Arc<Daemon>,
        session: &SessionId,
        folders: &[(PathBuf, RepoId)],
    ) -> Result<Cast, RpcError> {
        let all = folders.iter().map(|(folder, _)| folder.clone()).collect();
        let found = read_definitions(daemon, all, |home, trusted| {
            Places::read(home, trusted, &ARMS)
        })
        .await?;
        let mut repos = Vec::new();
        for (folder, repo) in folders {
            let own = found.repos.iter().find(|own| own.folder == *folder);
            let files = own.map(|own| own.files.clone()).unwrap_or_default();
            let off = arms_off(daemon, Some(session), vec![folder.clone()]).await?;
            let names = off.iter().map(|off| off.name.clone()).collect();
            repos.push(RepoCast {
                repo: repo.clone(),
                arms: Arms::new(files, found.yours.clone()).without(names),
                off,
            });
        }
        Ok(Cast {
            repos,
            changed: None,
            for_task: None,
            started: Vec::new(),
        })
    }

    pub fn for_task(self, for_task: ForThisTask) -> Cast {
        Cast {
            for_task: Some(for_task),
            ..self
        }
    }

    pub fn in_run(self, run: &TaskRun) -> Cast {
        let spot = |arm: &RunArm| Spot {
            stage: arm.stage.clone(),
            arm: arm.name.clone(),
        };
        Cast {
            started: run.arms.iter().map(spot).collect(),
            ..self.for_task(run.for_task.clone())
        }
    }

    fn needs(&self, stage: &LoopStage, arm: &str) -> bool {
        self.started.contains(&Spot::of(stage, arm))
            || self
                .for_task
                .as_ref()
                .is_none_or(|task| task.needs(stage, arm))
    }

    pub fn arm_named(&self, name: &str) -> Option<Part> {
        let first = self.repos.first()?;
        Some(Part {
            arm: first.arms.running_for(name)?.clone(),
            repo: first.repo.clone(),
        })
    }

    pub fn after(self, changed: ChangedFiles) -> Cast {
        Cast {
            changed: Some(changed),
            ..self
        }
    }

    fn repos_of(&self, stage: &LoopStage) -> &[RepoCast] {
        match stage.runs {
            StageRuns::PerRepo => self.repos.as_slice(),
            StageRuns::Once | StageRuns::PerStep => &self.repos[..self.repos.len().min(1)],
        }
    }

    pub fn left_out(&self, stage: &LoopStage) -> Vec<LeftOut> {
        let left_out = self.repos_of(stage).iter().flat_map(|cast| {
            let names = stage.arms.iter();
            names.filter_map(|name| {
                if let Some(arm) = cast.arms.running_for(name) {
                    return (!self.needs(stage, &arm.name)).then(|| LeftOut {
                        arm: arm.clone(),
                        repo: cast.repo.clone(),
                        off: ArmOff::NotNeeded,
                    });
                }
                let arm = cast.arms.for_name(name)?;
                Some(LeftOut {
                    arm: arm.clone(),
                    repo: cast.repo.clone(),
                    off: cast.where_off(&arm.name)?,
                })
            })
        });
        left_out.collect()
    }

    pub fn parts(&self, stage: &LoopStage) -> Vec<Part> {
        let parts = self.repos_of(stage).iter().flat_map(|cast| {
            let arms = stage.arms.iter();
            arms.filter_map(|name| {
                let arm = cast.arms.running_for(name)?;
                let plays = self.needs(stage, &arm.name) && self.is_wanted(arm, stage, &cast.repo);
                plays.then(|| Part {
                    arm: arm.clone(),
                    repo: cast.repo.clone(),
                })
            })
        });
        parts.collect()
    }

    fn is_wanted(&self, arm: &Arm, stage: &LoopStage, repo: &RepoId) -> bool {
        let Some(changed) = self.changed.as_ref().filter(|_| !arm.changes.is_empty()) else {
            return true;
        };
        let is_seen = |other: &RepoId| stage.runs != StageRuns::PerRepo || other == repo;
        changed
            .iter()
            .filter(|(other, _)| is_seen(other))
            .any(|(_, files)| changes::matches(&arm.changes, files))
    }

    pub fn plays(&self, stage: &LoopStage) -> bool {
        !self.parts(stage).is_empty()
    }
}

impl RepoCast {
    fn where_off(&self, arm: &str) -> Option<ArmOff> {
        let places = || self.off.iter().filter(|off| off.name == arm);
        let is_off_in = |is_it: fn(&ArmOffPlace) -> bool| places().any(|off| is_it(&off.place));
        if is_off_in(|place| matches!(place, ArmOffPlace::Session { .. })) {
            Some(ArmOff::Session)
        } else if is_off_in(|place| *place == ArmOffPlace::You) {
            Some(ArmOff::You)
        } else {
            places()
                .next()
                .map(|_| ArmOff::Repos(vec![self.repo.clone()]))
        }
    }
}

pub fn without_scratch(
    mut folders: Vec<(PathBuf, RepoId)>,
    scratch: Option<&Path>,
) -> Vec<(PathBuf, RepoId)> {
    let is_yours = |folder: &Path| Some(folder) != scratch;
    if folders.iter().any(|(folder, _)| is_yours(folder)) {
        folders.retain(|(folder, _)| is_yours(folder));
    }
    folders
}

pub fn folders_of(identified: &Identified, first: Option<&RepoId>) -> Vec<(PathBuf, RepoId)> {
    let mut folders: Vec<(PathBuf, RepoId)> = Vec::new();
    for (folder, repo) in &identified.repos {
        let Some(repo) = repo else { continue };
        if !folders.iter().any(|(_, known)| known == repo) {
            folders.push((folder.clone(), repo.clone()));
        }
    }
    folders.sort_by_key(|(_, repo)| Some(repo) != first);
    folders
}

pub fn loop_for(loops: &Places<Loop>, shipped: &[Loop], intent: Intent) -> Option<Loop> {
    let of_repos = loops.repos.iter().flat_map(|repo| &repo.files);
    let files = of_repos.chain(&loops.yours);
    let is_for = |found: &&Loop| found.fields.intent == Some(intent);
    files
        .filter_map(|file| file.read.as_ref().ok())
        .chain(shipped)
        .find(is_for)
        .cloned()
}

pub fn find_loop(loops: &Places<Loop>, name: &str) -> Option<Result<Loop, FileError>> {
    let repos = loops.repos.iter().flat_map(|repo| &repo.files);
    let mut broken = None;
    for file in repos.chain(&loops.yours).filter(|file| file.name == name) {
        match &file.read {
            Ok(found) => return Some(Ok(found.clone())),
            Err(error) => broken = broken.or(Some(error.clone())),
        }
    }
    let shipped = shipped_loops().into_iter().find(|own| own.name == name);
    shipped.map(Ok).or_else(|| broken.map(Err))
}
